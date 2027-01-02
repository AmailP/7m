# 7m: design

## Intent

A sim-level driving game: a lightweight open-wheel roadster in an empty parking lot.
Handling must emerge from physics (FEM spaceframe, linkage suspension, Magic Formula tyres,
engine and driveline model, RK4), not from tuned arcade rules. Graphics are deliberately
low-fi and fun.

- Goals: believable behaviour of a light, rear-drive car on semi-slicks (lift-off
  oversteer, power slides, donuts, brake lock-ups), visible frame flex, live telemetry,
  testable physics.
- Non-goals: tracks, AI, laps, multiplayer, damage, photorealism, browser build.
- Anti-goals: arcade fudge factors (grip multipliers, yaw assists, fake drift); physics
  that only works at one frame rate; physics tied to Bevy.

## Approach

1. **Full FEM integrated tube by tube**: rejected. Steel tubes give kHz+ modes; explicit
   RK4 would need microsecond steps.
2. **Rigid chassis, FEM only for display**: rejected. Flex would not affect handling.
3. **FEM frame reduced to rigid body + lowest free-free flex modes (mean axis), RK4 at
   1 kHz**: chosen. Flex feeds back into suspension pickup positions and wheel loads.

## Layout

Cargo workspace:

- `crates/m7-physics`: a library of its own. Depends on `nalgebra`, and on `serde` and `ron`
  to read a car's file. `f64` throughout. No Bevy, deterministic.
- `crates/m7-app`: the game (binary `7m`), Bevy front end: window, HUD, input, contacts,
  cones, setup drawer, telemetry, force feedback. Depends on `m7-physics`.
- `crates/m7-controls`: the input of the player's devices shaped into a car's controls, and `crates/m7-files`:
  the player's folders and files. Both stand below the game.
- `crates/m7-scene`: real-road scenes. The join of the scene bricks' folders, the scene it makes, and `SceneTerrain`, the `Terrain` the car drives on there. Depends on `m7-physics`
  (for the trait).
- `crates/m7-mcp`: stdio MCP server that relays setup-tuning tools to a running game over
  its local control channel (opened only with `--control`).

## Coordinates and units

SI units. Right-handed, **X forward, Y up, Z right** (matches Bevy's Y-up). Chassis frame
origin: on the ground plane, mid-wheelbase, on the centreline, at design ride height. The
ground is a height field (`Terrain`): flat asphalt with raised islands, kerbs, speed bumps
and a loading platform.

## Vehicle data (la Scheggia: `assets/cars/scheggia/car.ron`)

- Wheelbase 2.225 m, track 1.336 m front / 1.316 m rear, tyre radius 0.270 m
  (185/55R13-class front, 215/55R13-class rear).
- Mass with a 75 kg driver ≈ 640 kg; static rear weight 53–57 %.
- Unsprung: front corner 22 kg each; de Dion rear assembly 62 kg.
- Engines: 2.0 l four-cylinder, ≈ 180 bhp at 7300 rpm, ≈ 194 Nm at 6100 rpm, limiter
  7600 rpm (default); 1.6 l four-cylinder, ≈ 135 bhp at 6800 rpm, ≈ 165 Nm at 4100 rpm,
  limiter 7100 rpm. Idle 900 rpm.
- Sequential 5-speed: 3.136, 1.888, 1.330, 1.000, 0.814; reverse 3.2; final drive 3.92.
  Clutch-type limited-slip differential with preload and ramp locking (separate drive and
  overrun ramps) and an optional viscous term. The diff is chassis mounted (de Dion).
- Brakes outboard on all four, no ABS, 62 % front. Handbrake on the rears.
- Aero: drag area and small front / rear lift.
- Coil-overs with separate bump and rebound damping, bump and droop stops; front
  anti-roll bar only.

Every value that a driver would adjust is a tunable (setup drawer, control channel);
`crates/m7-app/src/tuning.rs` lists them with ranges.

## Vehicle data (il Camoscio: `assets/cars/camoscio/car.ron`)

A small 1980s three-door hatchback with part-time four-wheel drive. Its file
gives every figure with the kind of source it comes from beside it
(owner's data sheet, factory engine chart, catalogue data, a secondary-source summary
marked unverified, values derived from hardware dimensions, estimate); the app cannot
select it yet. Where hardware dimensions are known, the rates are computed from them, not
fitted: the front coil from wire, diameter and coils (G d⁴ / 8 D³ n, 20.1 kN/m), the rear
leaf from length and width with an assumed two-leaf pack (8 E n b t³ / 3 L³, 23.5 kN/m),
the tyres' radial rate from the loaded static radius at the front corner load (120 kN/m;
the rear scaled by pressure), the brake torques from pedal force, master cylinder, caliper
piston, disc radius, wheel cylinder and drum (900 / 310 Nm per wheel at a 500 N pedal),
and the lower spring seat from the coil's free length.

- Length 3.390 m, wheelbase 2.170 m, track 1.254 m front / 1.258 m rear, tyres 145 R13
  (radius 0.281 m), ground clearance about 180 mm (sump and differential housing).
- Tyres: two sets, `tyres` in the file; it comes with the first,
  the period factory fitment, 145 R13 M+S (mud and snow, block
  tread). The alternative is a road-pattern 145/80 R13 radial of the period. No force
  data was found for either; the values are estimates, the curves built from an initial
  slope, a peak friction and the usual Magic Formula shape ranges, not by placing the
  peak. Road set: cornering coefficient 0.20 per degree at the nominal 2400 N (period
  radials about 0.17-0.23, bias-ply 0.12-0.16; 483 N/deg at the static front load,
  422 N/deg at the rear), peak 1.05 / 1.00 longitudinal / lateral, shape factor 1.40,
  curvature -1.0, slip stiffness 18 per unit slip of load, rolling resistance 0.013.
  That puts the lateral peak at 10.7 degrees at the nominal load (9.3 at half, 16.2 at
  twice the load; period radials 8-12), the longitudinal at 12.5 % slip, with 0.84 of
  the peak left at 90 degrees or locked. The M+S set is derived from it with the
  differences that published comparisons of block-tread and road tyres show on tarmac,
  taken from the middle of their typical ranges, not fitted to any performance figure:
  peak friction 12 % lower (0.92 / 0.88), cornering stiffness 20 % and slip stiffness
  25 % lower (tread blocks bending in series with the carcass), shape factor 1.35 for a
  gentler fall-off (0.88 of the peak at 90 degrees), the road set's curvature; that
  puts its peaks at 12.4 degrees and 15.4 % slip, 1.16 and 1.23 times the road set's.
  Relaxation lengths 0.65 / 0.23 m against 0.55 / 0.22 m, rolling resistance 0.016
  against 0.013 (block treads 15-30 % higher), and the same vertical rate (at the same
  pressure the carcass and the air set it; the deeper tread's few per cent of series
  compliance is inside the uncertainty of the derived rate). On the M+S set the model
  gives 139 km/h top speed against the period 134-135 (the road set 141): at 139 km/h,
  drag 694 N (26.8 kW) and rolling resistance 126 N (4.9 kW). The 4 % excess is not
  tuned away; candidates are the drag area (an estimate), the transmission losses and
  the engine chart above 5700 rpm
  (extrapolated).
- Mass 740 kg kerb (catalogue), 815 kg with a 75 kg driver; front share 56.5 %, sprung
  CG 0.55 m off the ground. Unsprung: front corner 27 kg each, rear axle 68 kg.
- Transverse 1.0 l four-cylinder: the WOT table is the factory torque and power chart
  digitised between 2000 and 5700 rpm (about 48 CV, 35.4 kW at 5500 rpm; 69-70 Nm at
  3500 rpm); outside that range it is extrapolated and marked so. Limiter 6000 rpm.
- Five-speed 3.909, 2.056, 1.344, 0.978, 0.780; final drive 5.455 (11/60). Front drive with
  an open differential; a lever couples the rear axle through a take-off beside the
  gearbox and a three-piece propeller shaft (two sprung centre bearings) to an open rear
  differential in the axle, with no centre differential and no free-wheeling hubs, so the
  rear final drive and the shaft always turn with the rear wheels.
- Front: struts with coil springs, lower arms with compression/tension rods, rack behind
  the axle, unassisted, no anti-roll bar. Rear: rigid axle on 715 mm longitudinal leaf
  springs with separate dampers behind the axle; its bump rubbers and droop limit act on
  the leaves' line over the seats (see Suspension). Front discs, rear drums with the rear
  brake a fixed proportion of the front (no pressure limiting valve modelled: a parts
  listing names a regulator for the family, no figure of it was found), no ABS. From
  100 km/h a rear wheel locks first up to 0.7 of the pedal (50 m, 0.78 g on average), a
  front one on a harder pedal; the shortest stop is 47.7 m (`tests/camoscio.rs`,
  `braking_from_100`).
- Body: unibody as a coarse equivalent beam frame (below), torsional stiffness 5500
  Nm/deg between the axle planes (inside a secondary source's 4500-6000; no primary
  figure was found).

## Vehicle data (la Piera: `assets/cars/piera/car.ron`)

A small, rounded, rear-engined two-door city car of the 1960s (the 1965-72 version).
Its file gives every figure with the kind of source it comes from beside it
(specification database or encyclopaedia, parts catalogue, sale listing,
later magazine review, enthusiasts' forum quoting a period road test, workshop figures
relayed by a reviewer, derived, estimate, assumed). Few
hardware dimensions were found, so most rates come from assumed hardware sized by a
stated rule; each input stands on its own basis and none is adjusted to a performance
figure.

- Length 2.97 m, width 1.32 m, wheelbase 1.840 m, track 1.121 m front / 1.135 m rear,
  tyres 125-12 (radius 0.255 m), ground clearance 130 mm (the model: 131 mm, at the
  leaf's mounts). Turning circle 8.6 m: the steering travel is set from it (2.5 turns
  lock to lock assumed; the box is a worm type, modelled as the equivalent rack over the
  track rods' inner ends).
- Mass 520 kg kerb (DIN, database), 595 kg with a 75 kg driver; front share 37.9 % with
  the driver, 37.7 % at kerb, from the component masses (no published figure found).
  Sprung CG 0.49 m. Unsprung: front corner 18 kg, rear arm and wheel 22 kg.
- Engine: 499.5 cc air-cooled vertical twin behind the rear axle, 18 CV DIN (13.24 kW) at
  4600 rpm and 31 Nm (published), net at the flywheel (fan and dynamo not subtracted
  again). The torque speed (3500 rpm) and the curve elsewhere are estimates: above the
  power peak torque falls about 13 % per 500 rpm (95 % of peak power at 5000 rpm, 80 %
  at 5500), the usual fall of period small pushrod engines with one small carburettor,
  not this engine's (none found). The model: 13.25 kW at 4600, 31 Nm at 3500. 360 degree
  crank, the cylinders firing alternately, one each revolution
  (`EngineParams::cylinders`, `firing_deg`; data only, the torque model is a cycle mean).
  Friction scaled from la Scheggia's by displacement (1.8 bar motoring mean effective
  pressure at 4600 rpm). No limiter and no factory maximum speed found: valve float is
  assumed from 5000 rpm and modelled as the torque fading to nothing by 5500 rpm (the
  fuel-cut ramp used as a fade).
- Gearbox without synchromesh (`DrivelineParams::crash_box`, below), four speeds 3.700,
  2.067, 1.300, 0.875 (a sale listing; workshop figures relayed by a reviewer, 4th also
  listed as 0.872), reverse 5.14 (unsourced, flagged); final drive 41/8 (parts catalogue;
  workshop, relayed), open differential in the transaxle casing bolted to the body
  (`DiffMount::Body`), half shafts with joints to the rear wheels. Efficiency 0.87 in
  every gear (all indirect; textbook 0.86-0.88). The engine turns about +X (timing end
  rearwards, clockwise seen from it; assumed).
- Front: a transverse leaf spring that is also the lower locating member
  (`TransverseLeaf`, below), upper wishbones, kingpin carriers, separate telescopic
  dampers, no anti-roll bar. Three leaves 45 × 4.5 mm, mounts ±200 mm (assumed: sized for
  about 500 MPa static stress; the model's is 561 MPa): heave rate 8.3 kN/m at each eye,
  roll rate 13.7 kN/m (1.65 times), ride frequency 1.41 Hz.
- Rear: semi-trailing arms (`SemiTrailing`), pivot axis swept 25 degrees and level
  (assumed; no drawing found), coil springs (11 mm wire, 101 mm outside, 6 coils,
  assumed: 33 kN/m, 1.39 Hz) and separate dampers. Camber -0.073 deg/mm, roll centre
  169 mm, toe-out 0.37 deg at ±60 mm; the contact path's slope at ride height 0.31, so
  the rear lifts by 0.31 times the difference of the outer and inner side forces (the
  cornering test prints it).
- Drums all round, 170 mm with 170 × 31 mm shoes (workshop, relayed), leading-trailing
  shoes (brake factor 2.0), 3/4 in front and 5/8 in rear wheel cylinders, 3/4 in master
  cylinder, pedal ratio 4.5 (assumed): 382 / 266 Nm per wheel at a 500 N pedal, 59 %
  front (ideal at 0.8 g: 58 %).
- Tyres: built on their own basis, not scaled from another car's. Reference load 2650 N
  (load index 62 assumed for a period 125-12). The radial (fitted): peak friction
  0.88 lateral / 0.92 longitudinal at the reference load, load sensitivity -0.10 (0.94
  at 900 N, 0.85 at 3500 N), cornering coefficient 0.17 per degree at 1.6 bar;
  the cross-ply: 0.80 / 0.85, 0.13 per degree, gentler fall-off, longer
  relaxation. With these stiffnesses the lateral peaks fall at about 11 (radial) and 16
  (cross-ply) degrees at the reference load, later than the 6-8 / about 9 degrees a
  reviewer estimated; the stiffness that would give those (0.22-0.28 per degree) is
  more than a narrow tyre at 1.2-1.6 bar is expected to have, so it is not used. Which
  construction the cars left the factory on is unclear (parts suppliers list a radial as
  original); both sets are kept. Pressures 1.2 / 1.6 bar (workshop, relayed). Pressure
  sets the radial rate (proportional), the cornering stiffness (∝ (p / 1.6)^0.4 radial,
  ^0.5 cross-ply; assumed relation of the published order) and rolling resistance
  (0.016 radial / 0.019 cross-ply at 1.6 bar, ∝ p^-0.4); other pressures go by these
  laws (`tyre::Inflation`).
- Aero: Cd 0.46 (estimate: no measurement found for this car; the published 0.38 has
  none behind it; period small cars measured 0.45-0.48) × 1.44 m² (the front view's
  sections, 0.82 of width × height).
- Body: unibody as a coarse equivalent beam frame, torsional stiffness 3370 Nm/deg (about
  3500 assumed: a small unibody with an opening fabric roof); fuel tank and spare wheel in
  the front compartment, engine (62 kg), gearbox and final drive (28 kg), battery and
  silencer at the back.

Against the period figures: top speed 100.2 km/h at 4830 rpm in 4th (period "over 95
km/h"), power-limited below the valve-float fade: 316 N of drag and 98 N of rolling
resistance take 11.5 kW at the wheels. 0-80 km/h 33.2 s (database 28.6 s, of unclear
origin) and 0-50 mph 33.6 s (a period road test of the earlier car: 31 s), with the
assisted changes' 1.6-2.1 s each. Cornering on a 20 m circle (ground-plane lateral
acceleration, speed × yaw rate): understeer gradient 0.87 deg/g of road-wheel angle at
the factory pressures, 0.15 with 1.6 / 1.6 bar, -0.29 (oversteer) with the rear at 1.0
bar; roll 10.5 deg/g; limit 0.71 g radial, 0.61 g cross-ply. Lift-off at 0.87 of the
limit tightens the line (curvature up 19 % in 1.25 s, sideslip 2.7 degrees at most) and
the car does not spin; trail braking into the same circle from 60 km/h does not spin
either (sideslip at most 2.6 degrees). No period handling figures were found; these are
the model's, not validated.

## Vehicle data (la Peperina: `assets/cars/peperina/car.ron`)

A five-door front-drive supermini of about 2000 (the South American market's version with
the 1.6 litre eight-valve single-cam four), prepared for one-make club circuit racing:
her file is the race car; the road car as sold is a file of the tests
(`crates/m7-physics/tests/data/peperina-road.ron`, held against published road-car figures). The
file gives the base car's figures with the kind of source (specification database, launch article,
gearbox ratio guide, forum, derived, estimate, assumed) and states the race preparation as
our own specification, item by item, each with the club practice it follows. The game
drives the race car (`--car peperina`, the O cycle, the drawer's Car row); the road
trim is only for the tests.

- Base car (database unless said): length 3.823 m, width 1.634 m, wheelbase 2.446 m,
  track 1.434 / 1.378 m, kerb 1025 kg; 1598 cc, 82.07 × 75.5 mm, 9.5:1, 95 cv (69.9 kW)
  at 5500 rpm, 138 Nm (its speed, 4250 rpm, assumed: the database's 2250 is taken as a
  misprint); five speeds 3.58, 1.93, 1.28, 0.95, 0.76, final 3.82 (a ratio guide's figures
  for the same gearbox behind a 1.6; weak); 175/65 R14; ventilated front discs and rear
  drums (sizes assumed); MacPherson front, twist-beam rear; turning circle 10.3 m (the
  steering travel is set from it; 3.0 turns assumed); Cd 0.34 on 1.86 m² (database; the
  measuring basis not stated). Body torsional stiffness about 9000 Nm/deg assumed.
- Masses item by item (`MASS_ITEMS`, each against an independent band in the test): the
  body in white 240 kg (assumed, superminis of the time 220-260), corners, power train,
  doors, glazing, interior, fuel and so on; what the items do not find, 65 kg (6 % of the
  kerb mass: wiring, glass, small parts), is a flagged remainder that the race car keeps.
  Front share of the road car with its 75 kg driver 59 % (no published figure; from the
  items); the race car's, 61 %, is given with its preparation below.
- Front strut geometry (estimate on the layout of front-drive struts of the time, not
  measured): the design point is kingpin inclination 13.0 deg, scrub radius −5 mm (the
  axis meeting the ground 5 mm outboard of the tyre's centre plane, `SCRUB_DESIGN`),
  kingpin offset at the hub 58 mm, caster about 2 deg. The road car as modelled, at rest
  on its loaded tyres and −0.5 deg of camber, measures 13.0 deg, caster 2.1 deg, scrub
  −2.7 mm and 57.9 mm of offset (the kinematics test prints them). The race camber
  comes from camber plates: the strut top moved inboard, the strut turning about the
  lower ball joint by 2.5 deg; with the roll-centre joints below, the race car has 15.0
  deg of inclination, +10 mm of scrub and 63 mm of offset at −3.0 deg camber.
- Race preparation (spec; regulation style assumed: one-make club racing on a production
  shell, interior fully stripped, the dash moulding, door skins with glass and winders,
  all glazing, lights and bumper skins kept): seats, bench, belts, carpets, headlining,
  door cards, trims, deadening, spare, power steering, heater, bumper beams, airbag
  wheel, production battery and exhaust out (270 kg with the road driver and 42 l of
  fuel); cage 48 kg, race seat and harness, quick-release wheel, extinguisher and cut-off,
  light battery, 4-2-1 exhaust, 20 l of fuel and an 80 kg driver in (180 kg): 1010 kg (61 %
  front). Lowered 40 mm on the springs (the smaller wheels take the body down another 28
  mm: ground clearance 106 mm); roll-centre correction ball joints 25 mm longer with the
  kit's tie-rod-end spacer (front roll centre 114 mm; rear 132 mm); springs 60 / 70 kN/m
  at the spring, 51 / 46 kN/m at the wheel (motion ratios 0.92 / 0.81; 2.2 / 2.7 Hz);
  dampers 0.29 / 0.30 of critical in bump and 0.57 / 0.60 in rebound at the wheel; an
  uprated 22 mm front bar (uprated bars for superminis of the time 20-24 mm), a 28 mm bar
  welded inside the rear beam (club practice 25-30 mm); camber −3.0 / −1.5 deg; race
  pads, competition linings and a rear-line proportioning valve at 0.35, set by stab
  stops (the highest knob step at which no rear wheel locks in full-pedal stops from 100
  and 80 km/h, the pedal applied at once, in 0.05 s and in 0.2 s, in gear and in neutral,
  then one step back; 0.40 is clean, 0.45 locks the lighter rear wheel briefly); open
  differential (one-make club practice); the production final drive 3.82; the cage raises
  the body's torsional stiffness by half (assumed basis: welded cages in production
  bodies, 30-100 %); production rear bushes, 1.5 kN/mm radial (assumed).
- Race engine: not scaled to any target. A volumetric-efficiency model, torque = (η_ind
  VE ρ LHV / AFR − FMEP) V_d / 4π: indicated efficiency 0.37 at 9.5:1 (assumed, two-valve
  engines at full load 0.35-0.40), raised to 11.5:1 by the Otto ratio (γ = 1.3); FMEP
  0.80 + 0.08 N + 0.03 N² bar (N in 1000 rpm; motored strip-down data of roller-follower
  fours of 1.4-2.0 l); with these the road engine's published points give VE 0.83 at peak
  torque and 0.78 at peak power, the model's check. The race VE curve is the road
  engine's raised 12 % at its peak (race cam, ported head, 4-2-1 exhaust), the peak moved
  to 5500 rpm, falling above it because the specification keeps the production single
  throttle body and plenum manifold, whose runners are tuned for the road engine's
  mid-range. Two valves per cylinder do not cap VE at 1 (tuned runners exceed it); the
  frozen intake does. Result: 97 kW (130 bhp) at 6750 rpm, 163 Nm at 5000; limit 7200
  rpm (18.1 m/s mean piston speed). A freer specification with individual throttles on
  tuned runners (`cup_engine_free_intake`, VE peak 1.04 at 6500, limit 7500) would make
  125 kW (168 bhp) at 7000 rpm; not the default. 151 bhp at 7000 rpm would need VE 0.94
  there against this specification's 0.83.
- Tyres (`TyreSet`): the road 175/65 R14 (peak 1.00 lateral at 3500 N, 0.22 per degree at
  2.1 bar, radial 154 kN/m) and a 20.0 × 8.0-13 racing slick, 508 mm across with a 203 mm
  section on a 13 in rim (the club size for small front-drive saloons; 13 in slicks are
  0.50-0.53 m): 1.55 lateral / 1.60 longitudinal at its reference load, falling 0.20 per
  unit of load, 0.45 per degree at 1.9 bar, peaks at about 7 degrees and 10 % slip; radial
  219 kN/m at its pressure (inside the 190-300 kN/m makers give for such slicks) and a
  reference load of 3330 N, both from the 200/570 R14 slick's 230 kN/m and 3500 N by the
  radial-rate law √(width × diameter); relaxation lengths and rolling resistance (0.016)
  moved with the diameter: estimates on a stated basis (the published laboratory data of
  small racing slicks, their levels moved to tarmac). Pressure acts as
  in la Piera's tyres (radial rate ∝ p on a 0.35 floor for the slick, cornering ∝
  (p/p_ref)^n, rolling resistance ∝ p^-0.4); the laws are in the file's `inflation`.
- Twist-beam rear (`TwistBeam`, below): bushes 450 mm ahead of the wheel centres, the beam
  an inverted channel 100 × 70 × 4 mm (assumed) 150 mm behind them; its torsion rate from
  the section with half the welded ends' full warping restraint, 1.56 kNm/rad (the range
  0.4, St Venant alone, to 2.7, fully restrained; a stated partial value, not measured);
  the race car's 28 mm bar inside adds 4.8 kNm/rad.

Against the published figures (road car): 0-100 km/h 11.9 s (maker 10.9 s, a magazine's
12.7 s); top speed 191 km/h at 5200 rpm in 5th against the published 178-180, a miss of
7 %: the published Cd and area with the published power through this driveline do not
reproduce it (it would need Cd about 0.42); turning circle 10.2 m (published 10.3); stop
from 100 km/h 43.6 m (no published figure); in a full-pedal stop the rear wheels lock
after the fronts and stay locked (the production load-sensing rear valve is not
modelled). Race car (no figures to compare; the model's): 0-100 km/h 8.8 s, top speed 213
km/h at 6620 rpm in 5th (power-limited; above the 180-210 km/h band set before, for the
same reason), stop from 100 km/h 35.6 m (1.10 g); in full-pedal stops the fronts lock and
no rear wheel does, the lighter one's load touching zero for a moment in the slower
stabs; on a 40 m radius understeer 0.56 deg/g (road car 1.36), roll 1.53 deg/g (4.1;
1.48 per g at 0.9 g, 1.52 at 1.27 g), limit 1.29 g (0.83); the roll stiffness by hand
1.20 deg/g, 0.78 of it the suspension's (springs 42 %, bars and beam 58 %) and 0.42 the
tyres', the rest the frame's and the tyres' lateral compliance; lateral load transfer 56 %
front (63 %); the inside rear wheel keeps 232 N at the limit; rear compliance steer 0.03
deg per kN of axle side force, out of the turn. Lift-off at 0.90 and 0.95 of the limit: the
yaw rate rises 8.5 % and 10.6 % of its steady value above a speed-matched reference, the
sideslip stays under 1.3 deg, no spin; with a dab of brake (0.15 for 0.5 s) 29 % and
under 2.3 deg. Trail braking from 100 km/h does not spin; out of a hairpin at full throttle
in 2nd the inside front wheel spins up (slip 2.2) while the outside one holds about 2 %
slip.

## Vehicle data (la Paciosa: `assets/cars/paciosa/car.ron`)

A mid-size three-box family saloon of the mid 1970s, an original design inspired by the
four-door saloons of its period: steel unibody, a 2.3 litre 60-degree pushrod V6 in front,
a four-speed box, a two-piece propeller shaft (sprung) to a live rear axle on four links
with the open differential in it (unsprung). The file is the car with a 75 kg
driver, every figure with the kind of source (specification
database, brochure as quoted, reference table, parts catalogue, forum, derived, estimate,
assumed). The game side (`game:` in `assets/cars/paciosa/car.ron`) draws it in the parked
saloon's shell as a four-door: see [La Paciosa as drawn](#la-paciosa-as-drawn).

- Published (database or reference unless said): length 4.340 m, width 1.700 m, height
  1.362 m (all of the later series, from 1976; the drawn body has them), wheelbase
  2.579 m, tracks 1.422 / 1.422 m; kerb mass 1130 kg (the
  four-door in both trims), taken in the period definition, ready to drive with a full
  54 l tank and no driver (assumed: the definition is not stated with the figure); the
  75 kg driver is added once, as a mass item; 2294 cc, 90.0 × 60.14 mm, 79 kW (108 PS)
  at 5000 rpm, 177 Nm at 3000 rpm; four speeds 3.65, 1.97, 1.37, 1.00 (a brochure's
  figures for the 2.0 as quoted, and a forum's: weak, not confirmed for the 2.3), final
  drive 3.44 (forum, and a second database for the sister car: secondary); 185/70 R13
  radials; front discs 247.5 mm, rear drums 228.6 mm, servo; maker's top speed 173 km/h,
  0-100 km/h 11.5 s; turning circle 10.6 m (the rack travel is set from it; 4.0 turns
  lock to lock assumed).
- Engine: a torque table through the two published points, shaped like period curves of
  two-valve pushrod engines with one carburettor (the points between them estimates;
  below idle and above the published power point extrapolated, marked in the table).
  Past the power peak power falls to about 93 % at 1.1, 80 % at 1.2 and 57 % at 1.3
  times its speed, the same fall as la Piera's table, derived from that shape and
  not from the top speed. Six cylinders firing every 120 degrees. No limiter was fitted;
  the valve train's limit is taken as 6000 rpm, a plain assumption (no period red line
  found), modelled as a fuel cut over a 200 rpm band. Gearbox efficiency 0.92 in the
  indirect gears and 0.95 in the direct top, as la Scheggia's in-line box; rolling
  resistance constant with speed (0.013), as for every car.
- Masses item by item (`MASS_ITEMS`, each against an independent band in the test): the
  body in white 280 kg (assumed, steel four-doors of the time 250-310), engine 160,
  gearbox 32, doors, glazing, interior, fuel, spare, exhaust, propeller shaft, bumpers;
  front corners 38 kg each and the axle 105 kg unsprung (estimates from the parts). The
  remainder to the published kerb mass is 32 kg (3 %). Total with the driver 1205 kg,
  front share 55.3 %, CG height 0.496 m (no published figures: from the items). The steel
  shell's share is spread over the beam frame's nodes; its sections are sized to an
  assumed torsional stiffness of about 7000 Nm/deg (no figure found; the model gives
  7900, within the test's 15 %).
- Front (estimate from the layout, not measured): double wishbones, the lower one a
  single transverse arm with a tie bar running forward to the body; both pin-ended at the
  ball joint, so the arm and the bar make the lower wishbone (the real bar's rubber-bushed
  ends are taken as rigid). Both arms' pivot axes level in side view: no anti-dive and no
  pro-dive (no drawing or workshop figure found; level axes are the neutral choice, not
  fitted to a number). Kingpin inclination 8.5 deg, caster 2.0 deg, scrub +36 mm, camber
  −0.027 deg per mm of bump, roll centre 109 mm, the tie rod's inner joint placed for
  least bump steer (toe change under 0.2 deg over ±60 mm). The coil spring sits on the
  lower arm with the damper inside it: a 275 lb/in (48.2 kN/m, parts catalogue, weak)
  spring at 0.61 of the arm's length, modelled at the ball joint with its rate referred
  there (k f²); its reaction goes to the spring's top in the tower and, pulled the other
  way, to the arm's inner bush (`DoubleWishbone::coilover_second`), as on the real arm.
  An 18 mm bar (parts catalogue) on drop links.
- Rear (estimate from the layout): the live axle on two lower trailing arms (0.515 m,
  their front pivots 45 mm above the axle brackets: an estimate, no drawing or workshop
  figure found) and two upper arms angled inward to the differential housing; no Panhard
  rod and no bar (the parts listings show none; one reference also mentions a rear bar:
  left out, flagged). Coil springs on the lower arms at 0.77 of their length, 25 kN/m at
  the spring (assumed for about 1.3 Hz: no rate found for this car, so the rear
  ride-frequency check is circular; forum figures for replacement springs of the later
  sister car, 145-190 lb/in, put it at the bottom of that range), the dampers separate,
  on the axle.
- Tyres: a period 185/70 R13 radial on il Camoscio's road-tyre basis (peak 1.00
  lateral at 3000 N, 0.20 per degree, rolling resistance 0.013), radial rate by la
  Piera's law (137 / 152 kN/m at 1.8 / 2.0 bar, assumed pressures). Only the radial rate
  follows the pressure; the cornering stiffness does not vary with it. On loose ground
  (see Loose ground): contact width 150 mm, tread factor 0.30 (a road radial's
  rib-and-groove pattern, about 30 % void: an estimate, as il Camoscio's road
  tyre). Rear drive through an open differential on road tyres: it bogs down on dry
  sand (0.4 m in 10 s from rest), climbs 10 % on wet sand and 5 % on sandy loam, and
  rests on its floor in deep mud (the soil tables below).
- Body contact: 14 pairs of frame points (underbody, front panel, roof, pillars, boot)
  and 6 pairs on the outer skin, measured from the drawn body as the other cars' (see
  *Points on the outer skin*): the front wings' top front corners, the rear wings' top
  rear corners, the rear valance's lower edge, the bumpers' ends, the bonnet's front
  edge. The skin stood up to 26.2 cm past the frame points before; 6.2 cm is left (the
  front wing's lower edge ahead of the wheel).
- Brakes: two-piston fixed calipers (54 mm, assumed) on the 247.5 mm discs, leading and
  trailing shoes in the 9 in drums (19.05 mm cylinders, assumed), 100 bar at full pedal
  with the servo (assumed); one line pressure front and rear, no rear pressure valve
  (assumed, not verified either way): 1762 / 652 Nm per wheel, 73 % front (the ideal at
  0.8 g is 71 %). Drag: Cd 0.45 (estimate; no published figure, three-box saloons of the
  time measured 0.42-0.48) on 0.81 × width × height = 1.88 m².

The four-link axle's kinematics, from the linkage (the test checks each against the
geometry's construction): the upper arms cross 108 mm behind the axle at 420 mm, so the
roll axis runs through that point parallel to the lower arms: roll centre 429 mm at the
axle. The lower arms rise to the front, so the bump wheel moves back: roll steer 0.087
deg of axle yaw per deg of roll, out of the turn (roll oversteer); it equals the lower
arms' slope, which is an estimate: with level arms it would be none. Side-view instant
centre 2.80 m ahead of the axle and 0.42 m up: anti-squat 78 % at ride height, rising to
114 % at 75 mm of droop and falling to 75 % at 30 mm of bump. With rigid links the axle's
wind-up is kinematic: its pinion angle turns 0.20 deg nose-down per 10 mm of bump (−0.79
deg at 30 mm, +0.44 at −30 mm). No camber change in heave (a rigid axle).

Against the published figures: 0-100 km/h 11.5 s (maker 11.5 s); top speed
176 km/h at 5650 rpm in 4th against the maker's 173 km/h (+1.8 %, a hit), power-limited
below the assumed valve-train limit; quarter mile 18.1 s (no figure found); gear speeds
at 6000 rpm 52, 96, 139, 190 km/h; turning circle 10.5 m (published 10.6). No measured
figures were found for the rest; the model's: stop from 100 km/h 44.5 m (0.88 g), the
fronts lock first, the body pitching 3.9 deg nose-down (no anti-dive); on a 40 m radius
understeer 1.0 deg/g, below the 1.5-5 deg/g band set before running: a miss, not tuned.
About half a degree per g is taken away by the axle's roll oversteer, which comes from
the estimated lower-arm slope alone (with level arms about 1.5 deg/g). Roll 5.7 deg/g
over 0.1-0.5 g (5.3 at 0.3 g: roll grows faster than the lateral g), limit 0.78 g,
lateral load transfer 58 % front.

Roll by hand: springs and bar against the sprung mass alone give 4.2 deg/g; with the
tyres' vertical rates under the whole transfer, the sprung mass leaning over and the
unsprung masses' own transfer the hand estimate is 5.0 deg/g, with 55 % of the transfer
on the front. In steady cornering (`roll_and_transfer_in_steady_cornering`: 0.3 g on a
40 m circle, wheels rolling) the model rolls 5.3 deg/g, 4 % over the hand estimate, with
side forces 57 / 43 and 57 % of the transfer on the front. Each axle's transfer is also
set against an accounting from the model's own parts (springs and bar times the measured
suspension roll, the axle's measured side force at its roll centre, the unsprung masses
at hub height), within 5 %: front 4 % high, rear 1 %. That accounting is a consistency
check of the model, not a prediction: it uses the run's own roll and side forces.

How that test came to pass, in order: the bands (roll within 10 %, each axle within 5 %)
stood before the first run. That run missed: the accounting and the hand estimate then
had a term for the tyres' lateral deflection (each axle's load times the deflection, as
if the contact patches stayed behind while the car moved over them), worth 0.14 deg/g of
roll and 354 and 216 Nm per g of transfer at the front and rear, and with it the axles
came out 14 % and 8 % high. The term was then taken out of the accounting and the
estimate, for this reason: the model puts a tyre's forces at the contact point under the
wheel and keeps the carcass deflection as a state of the force, so the term does not
belong in a comparison with it. The passing run came after that change. It is a limit of
the tyre model: a real tyre's patch shift would add about that much.

A second probe pushes the car sideways at rest (`quasi_static_roll_under_a_lateral_force`:
the whole car's side force at 0.3 g put on the sprung centre of gravity, so the unsprung
masses get none), in three runs: flexible and rigid frame with the brakes on, rigid frame
with the wheels free. Its prediction is a hand estimate of its own from geometry, masses
and hand rates only: 5.8 deg/g, 3748 Nm per g of transfer in front and 2878 behind, with
the bands as above. With the wheels free it holds and is asserted: the car rolls
5.5 deg/g (5.6 % under), the front transfer is 0.6 % under and the rear 2.9 % over. With
the brakes on it is a miss, printed as one and not asserted: 5.0 deg/g (15 % under, the
same with a rigid frame), the front transfer 9 % under (3400 Nm per g) and the rear 13 %
over (3256). The locked wheels hold fore-aft forces of about 200 N at 0.3 g, opposite
left and right, against the car's turning, and the side force is shared 51 / 49 instead
of the sprung mass's 58 / 42; more of it then goes through the rear axle's high roll
centre (429 mm; front 109 mm, from the contact path in heave and in roll alike). Fed
with that share the estimate is 5.4 deg/g and the model 9 % under it: a diagnostic only,
since the share is the run's own. The accounting (the consistency check, as in the
cornering test but without the unsprung term) holds within 5 % on every run: front
within 1 %, rear 4.9 % short with the brakes on, on the band's edge, and 2.7 % short
with the wheels free.

Open after this: the braked miss against the plain estimate (the fore-aft forces' path
into the wheel loads through the rear links is in neither the estimate nor the
accounting), and the accounting's 2.7 % at the rear with the wheels free, unexplained.
Ruled out by runs: the frame's flexibility, the tyres' lateral deflection. An earlier
version of the at-rest accounting gave the unsprung masses a side force they do not get
in this probe, which made the rear look 10 % short.

Lift-off at 0.90 and 0.95 of the limit: the yaw rate rises 16 % and 20 % of its steady
value above a speed-matched reference, sideslip under 3.5 deg, no spin; with a dab of
brake 32 % and 39 %. Trail braking does not spin. Full throttle in 1st out of an 11 m
radius: the unloaded inside rear wheel spins up (slip 0.7) while the outside one holds
7 %, the two drive forces equal within 4 % (open differential). Axle tramp cannot appear
(rigid links, no bush compliance). A full-throttle start at 0.41 g pitches the body 0.91
deg nose-up (0.89 by hand from the load transfer and the 78 % anti-squat), and the
propeller shaft's torque reaction loads the left rear wheel 490 N more than the right
(430 by hand: the shaft torque times the front's share of the roll stiffness, over the
track).

## Vehicle data (the minibus: `assets/cars/berta/car.ron`)

A forward-control minibus of the mid 1960s with a row of side windows, an original design
inspired by the window buses of its period: the cab over the front axle, three benches,
an air-cooled 1.5 litre flat four behind the rear axle with a four-speed transaxle ahead
of it (final drive and open differential bolted to the body), swing half-axles with spur
reduction gears in the hubs, located by trailing spring plates on transverse torsion
bars, and at the front two transverse tubes with torsion leaf packs, each carrying a
trailing arm per side (the twin trailing arms). The file is the minibus with a 75 kg
driver, every figure with the kind of source (owner's manuals of
two model years, specification database, reference, parts listing, forum, derived,
estimate, assumed) and the simplifications. Its game side is described under
[The minibus as drawn](#the-minibus-as-drawn).

- Published (manual unless said): length 4.280 m, width 1.750 m, height 1.925 m,
  wheelbase 2.400 m, tracks 1.375 / 1.360 m, ground clearance 225 mm unladen; unladen
  mass 1150 kg with the driver (the manual's definition), gross 2070 kg, axle limits 950 /
  1150 kg; 1493 cc, 83 × 69 mm, 32.4 kW (44 PS) at 4000 rpm, 102 Nm at 2000 rpm
  (reference); four speeds 3.80, 2.06, 1.22, 0.82, final drive 4.375 and hub gears 1.26;
  7.00-14 cross-plies at 2.0 / 2.3 atü; drums all round, no servo; top speed 105 km/h;
  climbing at the gross mass 28 %, 14.5 %, 7.5-8 %, 4-4.5 % in the four gears; turning
  circle about 12 m (the track rods' travel is set from it), 2.8 turns lock to lock.
- Engine: a torque table through the two published points in the shape of period curves
  (estimates between, extrapolated outside; the point at 3500 rpm no steeper than the
  power peak's own line, so the peak stays at 4000 rpm), power falling past the peak as
  the other cars' tables. No governor or limit figure found: the torque fades from 4600
  rpm (assumed). Four cylinders firing every 180 degrees.
- Masses item by item (`MASS_ITEMS`): body in white 330 kg (assumed), engine dressed 110,
  transaxle 38, benches, glass, doors, fuel, the front beam with its leaves 38; front
  corners 36 kg and rear half-axles 50 kg each unsprung (estimates). The remainder to the
  published mass is 24 kg. Total 1148 kg, front 45.5 %, CG height 0.72 m (from the items;
  no axle loads published). Body torsional stiffness about 6000 Nm/deg (assumed; the
  model gives 5885).
- Front, twin trailing arms (`TwinTrailingArm`): arms 0.28 m long, level at rest, the
  tubes 0.20 m apart (estimates, no drawing found); kingpin inclination 4°20' and caster
  2°30' (an enthusiast site's figures for the earlier minibus, weak), scrub +71 mm, kingpin
  offset 95 mm at the hub. Two packs of 9 leaves (parts), 0.50 m active (estimate). No
  leaf dimensions, front wheel rate, ride frequency or laden ride height of this minibus were
  found (the manual's 200 mm loaded clearance is the heavier one-ton model's, on other
  springs), so the front rate is set by a design rule and is the car's weakest figure:
  the flat-ride guideline of vehicle dynamics texts (after Olley: the rear's ride
  frequency 10 to 20 % above the front's), with the middle of its range, 1.15, on the
  rear's 1.71 Hz: 1.49 Hz, 19.6 kN/m at the wheel, 1539 Nm/rad per wheel. The same rule
  applied at the gross load instead gives 19.0 kN/m, so the choice of load hardly
  matters. The leaves are then 4.17 mm thick at an assumed 25 mm width (derived, not a
  measurement), wound 24 deg at rest, 275 MPa. A 15 mm bar on the lower arms (fitted per
  the manual, size assumed). The first version had an assumed 25 × 2.9 mm leaf section
  (sized for 500 MPa at rest): 6.9 kN/m, 0.88 Hz, about 320 mm of static deflection; a
  stop above about 0.3 g put the front on its bump rubbers and a full-throttle start in
  first nearly lifted a front wheel (191 N), which the reviewer found.
- Rear, swing axles (`SwingAxle`): joints 0.10 m either side of the centreline at the
  half shafts' height, the half shafts 75 mm above the wheel centre (the hub gears' centre
  distance, assumed); spring plates 0.45 m long (estimate); bars 590 mm (parts), 29 mm
  (one retailer, weak), 0.54 m active. The plate's root is free sideways, so each wheel
  turns about the line from its tube's joint to its plate's root: a diagonal at about 45
  deg in plan with these estimates. Motion ratio 0.78, wheel rate 30.3 kN/m, ride 1.71 Hz.
- Tyres: a period light-truck cross-ply (own estimates on the cross-ply basis: 0.13 per
  degree at 3500 N, peak 0.80 lateral, 0.85 longitudinal, rolling resistance 0.015, radial
  rate by la Piera's law, 157 / 180 kN/m), loaded radius 0.32 m.
- Brakes: two leading shoes in front with 25.4 mm cylinders (parts), leading and trailing
  at the rear; master cylinder, rear cylinders, pedal ratio and force assumed: 1144 / 625
  Nm per wheel at full pedal, 65 % front. Handbrake through the shared linkage
  (`driveline::handbrake_hw`) on the rear drums: 2.0 × 3822 N × 0.125 m, 956 Nm per wheel.
  The drums sit on the wheels' side of the hub gears (the wheel's bolts go through the
  drum to the hub on the gears' output shaft: the layout of such hubs, general knowledge
  not checked in a document), so they turn with the wheels and no ratio comes between.
  Drag: Cd 0.44 (a period wind-tunnel test of a scale model, reference) on 2.98 m²
  (estimate from the front view's sections).
- Drive efficiency (`DRIVELINE_EFFICIENCY`), stage by stage at the middle of the usual
  textbook ranges for a gear stage with its shafts' bearings (recalled, not re-read):
  every gear one spur mesh, as in two-shaft transaxles of the kind, 0.985 (0.98-0.99);
  the spiral-bevel final drive 0.965 (0.95-0.98); the hubs' spur gears 0.985
  (0.98-0.99): 0.936 in every gear; the churning is the separate `spin_loss`, the seals
  are left out. (The first version took la Piera's 0.87 times 0.98, 0.853, with no
  basis of its own.) Open: la Piera, with a transaxle of the same kind, uses a
  whole-driveline textbook figure of 0.87 (its note says two meshes a gear); the two
  methods differ by about 8 %, and the top speed and 1st-gear climbing misses below
  follow from this figure.

The twin trailing arms, from the linkage (the test checks each against its hand figure):
the arms and the carrier make a parallelogram, so the stub axle rides an arc of the arms'
length without turning: no camber, caster or track change from the arms, the roll centre
on the ground. The track rods' inner ends sit at the swing lever on the centreline: in
bump and droop alike their arc pulls the steering arms in and both wheels toe out, 0.37
deg at ±30 mm, 1.5 deg at ±60 mm (within 3 % of the arc's hand figure). Turning about the
kingpin, that toe tilts the wheel by caster × steer (0.07 deg at ±60 mm) and swings its
centre back by the kingpin offset × steer.

The swing axle, from its rotation about the joint-to-root line: camber gain one swing
radius (0.58 m: 0.99 deg per cm, positive camber in droop); the contact moves out 0.7 mm
per mm of bump (half-track change −46 / +39 mm at −60 / +60 mm); toe change −0.3 deg at
±60 mm; roll centre 484 mm, on the line from the contact through the joint. Because the
line runs diagonally, the half-axle also pitches as it swings: 1.72 rad per m of travel.

The hub gears: the half shaft turns the other way from the wheel and carries the wheel's
torque over the ratio, and the gear case on the half-axle takes the rest, the wheel's
torque × (1 + 1/1.26) against the wheel's sense; the body's share at the differential
changes by the same amount, so the total is unchanged (`Axle::hub_reduction`, the
final-drive reactions in `car.rs`). Through the case's pitch this pushes the wheels down
and lifts the rear under power: at full throttle 26 mm in 3rd and 18 mm in 4th, the
gears' own share 33 and 22 mm (hand figures from the torque, the pitch and the wheel rate
within 6 %), on coasting the rear squats. With the wheels drooped the rear leans out at the top (about +1.3 deg at full
throttle at the top speed).

Against the published figures: top speed 113 km/h at 4140 rpm in 4th, power-limited,
against the manual's 105 km/h: a miss by +7.8 % (a database gives 110; with the earlier
efficiency of 0.853 it was 110 km/h, +4.9 %); climbing at the gross mass 32.3 %, 15.5 %,
8.7 % and 4.0 % against 28, 14.5, 7.5-8 and 4-4.5 %: 1st is a miss (16 % over), the rest
within 10 % (with 0.853: 29.1, 13.8, 7.8 and 3.3 %, 4th then the miss); the hand figures
before running were 26.5, 13.3, 6.7 and 3.4 % at 0.85. The gross load is placed within
both axle limits (930 / 1135 kg; the first placing put 1166 kg on the 1150 kg rear axle).
Turning circle 11.96 m. No period times were found: 0-50 km/h 7.2 s, 0-80 km/h 17.0 s,
quarter mile 23.5 s (hand 0-80 about 20 s). The rest has no published figure: stop from 80
km/h 32.3 m (0.78 g). The brakes' 65 % front is under the ideal 69 % at about 0.75 g, so a
progressively pressed pedal (nothing to full in 4 s,
`progressive_pedal_which_wheels_lock_first`) takes the right rear past 50 % slip first at
0.83 g, then the left rear, then the fronts; the braking test's fixed pedals show the same
at 0.8 (one rear locks), while a full pedal from the start locks the fronts first ([1, 0,
3, 2]): before the load moves forward the front brakes have about 1.6 times the torque the
front tyres hold off at their rest loads, the rears about 0.75 times. A firm stop at 0.49
g from 60 km/h puts 42 mm on the front wheels; their bump rubbers touch at 72 mm. A
full-throttle start in 1st leaves the front wheels 1230 N of their 2560 N, 58 mm drooped.
On a 40 m radius: understeer 0.84 deg/g over 0.1-0.3 g; roll 8.2 deg/g, inside the 4-9
deg/g band set before running at the rule's middle (the springs, bar and roll axis alone about 6, the tyres,
the body's twist and the CG's sideways shift the rest); the rear jacks up 38 mm/g, a miss
against the 40-100 mm/g band (hand 72 mm/g at small g); past 0.3 g the steer drops under
Ackermann on the slow run up the circle (oversteer from about 0.35 g), while held steady
at each level it stays 0.2-1.4 deg over Ackermann but for one level near neutral at 0.45
g; the limit, 0.554 g, inside the 0.55-0.80 g band at the rule's middle, 0.004 g from
its lower edge: the high rear roll centre
leaves the inner rear wheel little of its load, and the open differential gives the outer
no more drive than the inner can take, so the inner wheel spins up and the minibus drifts
wide. Lift-off at 0.90 and 0.95 of that limit: the yaw rate rises at most 4 %, sideslip at
most 5.2 deg, no spin, the rear settling as the gears' lift goes. Trail braking does not
spin. With the first front springs (6.9 kN/m) the roll was 10.6 deg/g and the limit 0.49
g, both misses; those springs were not chosen for any of these figures, nor are the
present ones. Across the rule's range (`flat_ride_ratio_sensitivity`, printed): at 1.10
(1.56 Hz, 21.5 kN/m) understeer 0.85 deg/g, roll 7.97 deg/g, limit 0.5640 g; at 1.15
0.84, 8.21, 0.5544; at 1.20 (1.43 Hz, 18.0 kN/m) 0.83, 8.43, 0.5502. Roll is inside its
band over the whole range; the limit is inside it over the whole range too, but at 1.20
by only 0.0002 g, on its lower edge, so the limit's hit rests on the rule's middle or
stiffer. Understeer hardly moves.

At the gross load the model trims its springs to the design height, as for every car; on
the unladen minibus's springs (`gross_load_on_the_unladen_springs`) the gross load settles the
front 75 mm, onto its bump rubbers (2000 N more a wheel would take 102 mm on the springs
alone), and the rear 84 mm; the front axle's tube then clears the road by 139 mm against
224 unladen. No laden height of this model was found to compare with; a minibus fully laden on
its bump rubbers is a limitation of the rule's front rate and of the estimated bump gap,
not a checked result.

Straight ahead with the steering held still the minibus holds its line at full and at part
throttle, with and without the hub gears' reaction (the yaw rate does not grow in 20 s).
With the first, soft front springs it wandered off at full throttle near the top speed in
a slowly growing curve (the yaw rate doubling in about 12 s).

Limits: the front spring rate is a design rule's, not a measurement: the car's weakest
figure, and roll, the limit, the jacking and the front's travel follow it. The swing
line's direction, and with it the hub lift, the camber and the jacking, follows from
three estimated figures (the plate's length, the joints' spacing and the plate's root out
from the centreline); the front arms' length and the bump rubbers' gaps are estimates
too. The torsion bar's couple on the floor, the leaves' friction, the box's
ratio curve and the steering damper are left out. In soft sand a clutch dropped at full
throttle steps the rear loads up from 3.1 to 5.4 kN in 30 ms (the gears' reaction on the
half-axles), which breaks the soil test's smoothness bounds (0.5 mm and 2 % a step) in
that onset: 0.81 mm and 3.3 %, printed as a miss; the bounds hold after it. The torsion
units' reaction reaches the flexing frame as a force at the pivot node without its couple
(front and rear); the flexing body's energy drift is printed only, as for the other cars
(it gains up to 64 J now, 542 J with the soft front springs).

## Vehicle data (la Gipippa: `assets/cars/gipippa/car.ron`)

An open 4x4 of the early 1980s, an original design inspired by the open utility cars of its period: a ladder frame, a live axle
on leaf springs at each end, an in-line six ahead, five gears, rear drive with a transfer case and a low range. The file is
the car with a 75 kg driver, every figure with the kind of its source beside it; the whole table is in
[her design note](superpowers/specs/2026-12-28-gipippa-design.md).

- Published: wheelbase 2.372 m, tracks 1.417 / 1.400 m, gears 4.03, 2.37, 1.50, 1.00, 0.76, low range 2.6, final drives 3.31,
  tyres, brakes, alignment and lock (factory manual); mass 1391 kg without a driver, mass centre and moments of inertia (a
  road-safety agency's measurements of a 1983 car); 83.5 kW at 3200 rpm, 285 Nm at 2000 rpm (databases).
- Weak or estimated: the springs' rates (25.2 / 37.5 kN/m a spring, an owner's calculation and a retailer's answer), the dampers'
  rates, the leaves' resistance to twist (2080 / 3970 Nm/rad; the estimate runs from 1050 to 3470 and from 2180 to 6110), the
  drag link's height and length, the drag area, the tyres' grip (il Camoscio's off-road set, scaled to the size).
- What comes out, beside the period's figures: 0-60 mph in 12.0 s with a driver's gear changes at 4000 rpm (13.7; changing at 3600 the change into fourth falls
  just before 60 mph, and it is 13.1 with the quarter mile in 19.1; the test does not say where its driver changed), a quarter mile in 18.9 s at
  71 mph (19.0 at 71), a turning circle of 11.3 m (10.9), the moment of inertia in roll 7 % high.
- Without a period figure to hold them to: top speed 147 km/h in fourth and 142 in fifth, about 0.65 to 0.75 g on a constant
  steer, 14 to 15 degrees of roll per g, tips over sideways at 41 degrees, climbs 70 % on dry tarmac in low and 40 % on
  the rear wheels alone.
- **In a fast bend she spins when the throttle is closed or the brake touched, and the edge is sharp.** Everything here is with the
  steering wheel held, from a steady 0.5 g. On lifting off the body slips to 3.4 degrees at 72 km/h in third, 6.4 at 90 in fourth, and
  she spins at 90 in third. With a light brake it is 5.8 degrees at 68 km/h, 7.6 at 72, and a spin from about 75. Il Camoscio
  slips to 4.8 degrees at 90 in fourth; la Piera spins there. What makes it: the bend tightens as she slows, from 0.5 to
  0.75 g at 90 in fourth, which is the limit of her grip; the engine drags on the rear wheels alone (with the clutch down 4.2 degrees
  instead of 6.4), and the weight that moves forward leaves the rear axle less. How near the edge is hangs on estimates: without the front
  leaves' twist she spins at 90 in fourth, with three times it she slips to 3.9; and on the tyres' reference load, 5687 N, his 2400 N
  scaled by the tyre's size (derived; the two sizes' load ratings agree): 5500 N turns the 7.6 degrees into 8.8. No measured
  handling was found to compare any of it with (`tests/gipippa.rs`, `lift_off_in_a_bend`). The rear brakes' valve makes the edge less sharp at
  72 km/h (14.1 degrees with one fixed split, and 43 with 5500 N) and leaves it where it is: she spins at 76 with either.
- **The valve costs no stopping distance while she is kept straight.** From 100 km/h, the shortest stop with no wheel locked is 43.0 m with it
  and 43.3 with one fixed split. With the steering wheel held still it is 60.5 and 58.9 m: she turns a little, and the rear wheel that this
  unloads locks at a lighter pedal: up to about 1 g the valve gives the rear brakes more than the split did (`stops_with_no_wheel_locked`).
- Simplifications: the front hubs are taken as locked; the knuckles' inertia about their pins is lumped; no steering damper
  or play; the tyres' grip does not follow their pressure.
- She is drawn from her file, `assets/cars/gipippa/gipippa.glb`: both axles on their wheels' centres, the leaves and the two propeller
  shafts as rods tied to them, both levers in their gates. The leaves' shackle ends are drawn up to 2 cm
  from the physics'.

## Vehicle data (la Lepre, la Scatoletta, la Zeppa, la Codamozza)

Four cars of 1972 to 1992, original designs inspired by the cars of their time. Each file (`assets/cars/<key>/car.ron`) is the car
with a 75 kg driver and a full tank, every figure with its basis beside it; [their design
note](superpowers/specs/2026-12-29-four-more-cars-design.md) has the tables of what comes out beside the published figures.

- **La Lepre**, a two-door sports saloon: struts at both ends. The transverse leaf behind is carried by the rear struts as two rates:
  16.6 kN/m at each wheel with both up, and 4.6 kN/m of coupling between them, which the axle's `anti_roll_bar` holds. Published from
  a homologation form; springs, dampers and alignment estimated.
- **La Scatoletta**, a small hatchback: struts without a bar in front, a dead axle on two leaves behind (`LeafAxle`), brakes without a
  servo. From a homologation form and the maker's brochure of July 1980; the front struts' geometry, the leaves and the tyres are il Camoscio's family (assumed).
- **La Zeppa**, a sports saloon with clutch, gearbox and limited-slip final drive at the rear axle: double wishbones on torsion bars, a
  De Dion axle with an anti-roll bar. The bar takes hold of the chassis at the two pairs of nodes of `bar_nodes`: at 15 m/s with
  the steering held (`the_rear_bar_holds_her_up`) it brings the roll from 6.75 to 5.36 degrees per g; on the 40 m circle she rolls 4.8. From a homologation form.
- **La Codamozza**, a small hatchback: struts in front, and behind a rigid tube on two arms and a middle pivot. It is the twist beam
  with its shear centre in the wheels' line, where each half turns about the line from its bush to the tube's middle, so the
  tube rolls whole (`tests/codamozza.rs`, `the_rear_axle_rolls_as_a_rigid_tube`). Her figures are from databases alone.
- **La Lepre, la Zeppa and la Codamozza are too fast at the top**, by 5 to 10 %: the drag areas are estimates, and the tyres'
  rolling drag does not grow with speed in this model.

## Vehicle data (il Soffione)

A turbocharged 2+2 coupé of 1986, an original design inspired by the cars of its time: [his design
note](superpowers/specs/2026-12-29-soffione-design.md) has the sources, the turbocharger's law and the tables of what comes out beside the
published figures.

- Engine in front, gearbox and open final drive at the rear axle; struts in front, semi-trailing arms on torsion bars behind, with a bar at
  either end. Sizes, gears, brakes and the turbocharger's wheels are a homologation form's; what the parts weigh, the dampers, the front
  joints and the alignment are estimates.
- **The boost comes too early in steady running**: from 1580 rpm (1770 with the published figures at their
  late ends), where two sources say 2200 and 3000, and at 2000 rpm he gives 306 Nm where the maker's brochure has 271. The likely reason is what
  the wastegate's control unit does below 3000 rpm: no source found.
- **He pulls too quickly from low revs**: 40 to 100 km/h in fourth in 10.2 s beside a tested 11.9, 60 to 120 in fifth in 12.5 beside 15.1. A
  passenger and the late ends of the published ranges make it 11.4 and 13.9. The time the boost takes by itself is unproven.
- His top speed, 255 km/h, stands above two tests (244 and 252) and beside a third (255).
- He is slower than the tests from rest (6.6 s to 60 mph beside 6.30 and 5.9) and has less grip on a circle than owners say (0.84 g beside
  0.88 to 0.91).

## Vehicle data (la Visiera, la Briciola, la Cassapanca)

Original designs inspired by the cars of their time, each with a design note of its own that has the sources and what comes out beside the
published figures: `docs/superpowers/specs/2026-12-29-<key>-design.md`.

- **La Visiera**, a mid-engined two-seater of 1974: the V6 lies across the car, double wishbones in front, struts on three rods behind.
  Sizes, gears, engine and brakes are from a homologation form; springs, bars, dampers, joints and drag are estimates. No valve in the
  rear brake line was found, and she has none. From rest she is beside her road test to 100 km/h (6.9 s, 6.8) and quicker
  to 160 (14.8 s, 16.0); she is faster at the top (242 km/h beside 237 and 225). At 235 km/h she steadies by herself after a small nudge of the steering; a harder one
  spins her (`she_steadies_after_a_nudge_at_speed`).
- **La Briciola**, a two-door saloon of 1964, 3.05 m long: engine and gearbox across the front, wishbones with the cone on the upper arm,
  trailing arms behind (`SemiTrailing` with its pivots in line). The cones' loads and rates are a supplier's published ones
  (`tests/briciola.rs`), sizes and gears a homologation form's; the arms' lengths, the dampers and the tyres' forces are
  estimates. The valve in her rear brake line is in a parts listing, its figures are assumed. She is too fast at the top: 164 km/h beside a
  road test's 156, with the 1071 162 beside 149, and too quick to 60 mph, 10.5 s beside 11.2. First gear has synchromesh here, which such a car lacks.
- **La Cassapanca**, a five-door estate of 1987: struts in front, a live axle on trailing arms with a Panhard rod (`PanhardAxle`). Sizes, weight
  and gears are from an owner's manual; the joints, the dampers and the drag's source are weak. A valve holds her rear brakes back
  from 50 bar on (workshop manual). Her handbrake holds the laden car on 18 % and does not lock the
  rear wheels. She turns in 10.5 m where the manual says 9.8, and reaches 100 km/h in 12.8 s, where tables without a source have 12.0
  to 13.0. From 100 km/h she stops in 45.3 m, 6.2 more than a road
  test of 2009, whose tyres are not said: about 18 % more grip would make it. No named road test with five speeds was found.
## Vehicle data (la Tozza)

A short, wide two-seat hatchback of 1980, an original design inspired by the cars of her time: [her design
note](superpowers/specs/2026-12-29-tozza-design.md) has the sources and the tables of what comes out beside the published figures.

- Engine lengthways behind the seats, gearbox and open final drive behind it; wishbones all round, torsion bars in front, coils behind, a bar at
  either end. Weights by axle, gears, brakes, tyre sizes and the turbocharger's wheels are published; the suspension's joints, the dampers,
  the rotor's inertia and the tyres' grip are estimates.
- She is slower to 60 mph than two tests (8.0 s beside 7.7 and 7.1) with the driver all cars share, and faster at the top (211 km/h beside
  195 and 204).
- The boost comes early in steady running, whole from 2250 rpm; a test felt it begin at about 3000.
- Less grip on a circle than a test measured (0.88 g beside 0.94), and a smaller turning circle than published (9.7 m beside 10.4).
- In a bend of 0.65 g at 80 km/h, the steering held, 10 % of the brake pedal brings her tail round; 5 % does not up to 0.7 g.

## Vehicle data (la Grintosa)

A wide-arched five-door hatchback of 1992 with four driven wheels, an original design inspired by the cars of her time: [her design
note](superpowers/specs/2026-12-29-grintosa-design.md) has the sources and the tables of what comes out beside the published figures.

- Engine and gearbox across the front, an epicyclic centre differential with a viscous coupling, a torque-sensing rear differential; struts
  and a bar at either end. The sizes, weights, gears, springs, bars, brakes and the engine's curves are her workshop manual's; the
  viscous coupling's torque is another car's, measured by an owner; the turbocharger, the dampers and the tyres' grip are estimates.
- She is slower from rest than the tests (7.1 s to 60 mph beside 6.0 and less) with the driver all cars share, and faster at the top (227 km/h
  beside 212 and 215).
- Below full boost she has more torque in steady running than the manual's curve, by half at 2000 rpm, where the boost takes nine seconds to come.
- A wider turning circle than published (11.7 m beside 10.4).

## Car description (`params`, `axle`, `driveline`, `car_file`)

A car is data: `CarParams`, read from its file `assets/cars/<key>/car.ron` (`car_file::CarFile`).
`Car::new` reads only the description, so a new car needs no change to the stepping code.
RON gives every figure back to the bit, so the file holds the very figures the physics uses; one
worked out from others has its working in the comment, and the car's tests work it out again
with the general formulas (`springs`). What a part's figures follow when a player changes them
is a law named in the file with its own figures: a tyre's pressure (`tyre::Inflation`), a coil
spring on a lever (`CoilOver::lever`), a bar inside a twist beam (`axle::InnerBar`). A spring of
rubber is a law of its file too (`params::Rubber`, below). The parts:

- **Body** (`Body`): a `FrameDef` (nodes, members, panels, lumped masses: the engine's
  position is its lumped mass, the node pairs for the torsional-stiffness load case),
  the node pairs between which frame twist is reported, and the body contact points with
  their stiffness and crush strength. A unibody comes in through the same type as a
  coarse equivalent beam frame (see Frame FEM).
- **Axles** (`Axle`): front and rear each have a `Suspension` kind plus alignment
  (camber, toe, caster adjust). A kind turns its geometry into rigid unsprung assemblies
  located by links for the generic linkage solver, one spring/damper unit per wheel
  (assembly point to frame node), and the frame nodes that react an anti-roll bar if it
  has one. Every wheel has one coordinate, its centre's travel: an independent kind gives
  one assembly per wheel, a beam axle one assembly with both wheels. The kinds:
  `DoubleWishbone` (5 links, 1 coordinate per corner; the tie rod moves with the rack on
  the front axle; its spring on the lower or the upper ball joint, `spring_at`, with the damper in it
  or by itself, `damper`), `DeDion` (4 links, 2 coordinates; an anti-roll bar if `bar_nodes` says what takes it), `MacPherson` (lower arm as two
  links, tie rod, and the strut's top mount held on the strut axis by two plane rows; 1
  coordinate), `LeafAxle` (rigid axle on two longitudinal leaves, with the fixed eye ahead
  of it or behind; 2 coordinates), `SteeredLeafAxle` (the same axle with steered wheels:
  knuckles on inclined pins, a track rod, a drag link and a steering box on the frame; 2
  coordinates),
  `TransverseLeaf` (a transverse leaf as lower locating member and spring, with upper
  wishbones; 1 coordinate per corner), `SemiTrailing` (an arm turning about the axis
  through two body pivots; 1 coordinate per corner), `TwistBeam` (two trailing arms
  joined by a beam soft in torsion; one assembly per half, held at its bush, 1 coordinate
  each, the two halves solved together: see Suspension), `FourLink` (a live axle on
  two lower trailing arms and two upper arms angled inward; 4 links, 2 coordinates) and
  `PanhardAxle` (a live axle on two trailing arms, torque rods and a Panhard rod; 4 links,
  2 coordinates).
  Spring/damper rates and stops (`front_coilover`, `rear_coilover`) and bar rates
  (`front_arb`, `rear_arb`) are per axle; the kind says where they act. A kind may give
  more units than one per wheel: each unit has a law (coil-over: spring, damper and stops;
  damper only: damper and stops; damping alone; stops alone; spring only; leaf: spring
  rate and inter-leaf friction)
  and acts between an assembly point and one frame node, or a point weighted between two
  frame nodes along X (a leaf between its eye and its shackle) or along Z (a transverse
  leaf's eye outside its two mounts, the far mount pulled down). A kind may also carry
  its own anti-roll coupling between two points of its left and right assemblies (the
  transverse leaf's), which then replaces the bar.
- **Drive layout** (`DriveLayout`): crank axis and engine mount nodes; the axle the
  gearbox drives and its final drive (`DiffKind::Open`; `ClutchLsd`, using the
  driveline's `lsd_*` settings; or `TorqueSensing`, with its own bias; `DiffMount::Body(nodes)` for a chassis-mounted final drive,
  `DiffMount::Axle` for a live axle, whose reaction then acts on the axle assembly); and an
  optional lever-selected `Transfer` that couples the other axle's final drive rigidly
  (ratio of the two carriers' speeds, input-shaft axis, its own final drive and the
  ratio of that final drive, the propeller shaft's inertia, whether the other axle has
  free-wheeling hubs, and a low range if the case has one; the lever's places are
  `TransferPlace`, set by `Car::set_transfer_place`, or by `Car::set_transfer` in or out); or, in place of a transfer, a
  `CentreDiff` that drives both axles all the time. The rotational solve handles rear, front,
  coupled and full-time drive; the coupling is an unbounded constraint whose torque is the wind-up.
  Gear ratios are a list (its length is the number of gears), with an optional direct
  gear; the handbrake axle, the rim contact (`Rim`) and the body contact limits are data
  too. `Car::new` checks the driven and handbrake axle indices (0 or 1).
- A pressure-reducing valve in the rear brake line (`BrakeParams::rear_valve`): the whole line pressure up to a cut-in and a share
  of the rise beyond it; the cut-in is fixed, or goes with the rear wheels' mean travel, which is how a part with a lever on the axle
  feels the load. `rear_max` is then the torque at the full line pressure. La Lepre's and la Grintosa's follow the load; la Scatoletta's, la Zeppa's, la
  Codamozza's, la Gipippa's, il Soffione's, la Tozza's and la Briciola's are fixed. Il Soffione's figures, 18 bar and 0.46, are relayed from the workshop manual by an owners' forum; la Grintosa's share, 0.36, is her workshop manual's. No figures of the others' good enough to take were found: the share, 0.4, is
  assumed between two of other cars (0.36, from a workshop manual, and 0.46, relayed from one by an owners' forum), and the cut-in is worked out from one assumption, both axles at the grip together in a stop of 0.85 g, the driver alone
  (`tests/brakes/mod.rs`). La Cassapanca's
  cut-in, 50 bar, is a workshop manual's; the same assumption would give 54. What comes out is in the four cars' [design note](superpowers/specs/2026-12-29-four-more-cars-design.md).
- The handbrake (`BrakeParams::handbrake_max`, per wheel of `handbrake_axle`, the rear on
  every car) adds to the foot brake's capacity on those wheels in proportion to the
  lever. On the cars with rear drums the torque comes from an estimated
  lever-and-cable linkage, the same for all of them but for the race-trim la
  Peperina's hand lever (`driveline::handbrake_hw`), and
  each car's own drums: 400 N at the grip (assumed as a hard one-armed pull; it is the
  most the type-approval rules for cars let a hand-operated parking brake need for
  its slope test, and a driver can pull harder), a lever of 7 to 1 (estimate), 0.7 of
  the pull through equaliser, cables and guides (estimate), half to each drum, and 3.9
  to 1 from the cable to each shoe, referred to the shoe's tip (estimate: a lever of
  about 5 in the drum, the strut just below the wheel cylinder; the mean of the two
  shoes): 3822 N a shoe, against the 1560 to 2850 N the wheel cylinders give at full
  pedal. Times the car's shoe factor and drum radius: 707 Nm on il Camoscio, la Lepre,
  la Scatoletta and la Codamozza, 650
  on la Piera, 688 on la Peperina's road trim, 874 on la Paciosa, 955 on the minibus
  (its drums sit on the wheel side of the hub gears, so no gear ratio multiplies it). The race-trim
  la Peperina has a lever of its own, 9 to 1 (an assumed part of its spec: an upright
  competition lever, grip about 400 mm from the pivot, pin about 45 mm, on the
  production cables and drums): 4914 N a shoe and 1017 Nm on its race linings (the
  rear-line valve does not touch it). It was fitted after the owner drove the car with
  the production lever (791 Nm) and asked for more; the ratio is a choice of part, not
  a measured one. The production cables then carry 3600 N at the pin against 2800 N,
  and each shoe gets 1.7 times the wheel cylinder's most; their stretch is not
  modelled. With 10 % less torque (915 Nm, a lever of about 8 to 1) the race car still
  locks both rears in the turn and turns as far (the handbrake test prints it). La Scheggia keeps its set
  900 Nm (no hardware behind it; the car is not to change).
  What this rests on. No drawing or measurement of any of these linkages was found: the
  three linkage figures are what such linkages usually are, not one car's, and the
  torque moves in proportion to each. A maker sizes the linkage to the car; one linkage
  for them all makes the torque follow the drum radius alone, so the light la Piera
  (3.2 times what holding it on a 20 % slope takes with four people aboard, 820 kg)
  probably gets more than it had. The only outside check is a floor, not a confirmation: the rules ask a
  hand-operated parking brake to hold the laden car on a slope (20 % today, 18 % in
  these cars' time), which on la Paciosa with four people aboard (kerb 1130 kg and
  4 x 75 kg, 1430 kg, no luggage: under its full laden mass) is about 400 Nm per wheel
  at 20 %; the model gives 2.2 times that.
  Before, the four cars had assumed round figures of 250 to 400 Nm, 0.44 to 0.69 of
  what a rear wheel holds off at its rest load, and a full pull in a straight line
  locked neither rear wheel on la Piera, la Peperina and la Paciosa and one
  on il Camoscio. Now it locks both on every car in a straight line from 30 to
  140 km/h (130 on the 4x4, 80 on la Piera, 100 on the minibus), in gear and with the
  clutch pedal down. At
  the rest loads the torque is 1.39 of the need on la Piera, 1.38 on the 4x4, 1.28
  on la Scheggia, 1.12 on the race-trim la Peperina on slicks, 1.04 on the minibus, 0.99 on
  la Paciosa and 0.92 on la Peperina's road trim: on the last two the wheels lock as the car slows and
  the weight leaves them. With 10 % less torque all of them still lock both rears in a
  straight line in gear at 60, 100 and 130 to 140 km/h (80 on la Piera, 100 on the
  minibus), la Paciosa after up to 1.1 s, the minibus after 0.55 to 0.68 s at 860 Nm (the
  handbrake test prints it; the turn was rerun for the race-trim la Peperina only).
  In a turn (60 km/h, 30 % of the lock) every car locks both. The other cars turn about
  135 to 200 degrees in two seconds; the minibus turns 83 (one rear stops after 0.30 s, the
  other after 0.84 s; why it turns less has not been measured). With the production lever (791 Nm, 0.87 of the rest-load
  need) the race-trim la Peperina locked only its inside rear there: the slick on
  the loaded outside wheel held the torque off and the car turned about 70 degrees
  (a test keeps that case). With the 4x4's lever in, the rigid transfer shares the torque over four tyres
  and nothing locks.
  Not modelled: cable stretch, fade, wear, a ratchet; and hand and foot brake simply
  add on the rear wheels (la Paciosa's rears reach 652 + 874 Nm with both), where in a
  drum the two work the same shoes and the larger would be nearer the truth.

Centre differential (`DriveLayout::centre`). Epicyclic gears behind the gearbox's final drive: they share its torque between
the axles in a fixed proportion whatever the speeds, so the input turns at the mean of the two carriers weighted by the
shares, and no power is made or lost. A viscous coupling between the two outputs takes torque from the faster axle and gives
it to the slower, by a law that is straight at small speed differences and a power of the difference above them. A
torque-sensing differential (`DiffKind::TorqueSensing`) lets one wheel have up to `bias` times the other's torque; with one
wheel unloaded the other gets nothing either. `Telemetry` has the coupling's torque and the four half shafts'. Not modelled:
the coupling's heating, the centre gears' own inertia and friction, a gearbox without synchromesh ahead of it (refused).
The laws and their figures: `docs/superpowers/specs/2026-12-29-grintosa-design.md`.
The gears' loss is taken at the wheels, from both axles by their shares, so the propeller shaft's torque is the one before it: up to a tenth high.

Part-time transfer details. The propeller-shaft torque is the coupled carrier's torque
divided by the coupled final drive's own ratio (not the driven one's), and the engine unit
takes the take-off gearing's reaction. Without free-wheeling hubs the coupled final drive
and the shaft turn with their wheels with the lever out too: their spin loss acts as an
idle open final drive and their inertia (half the shaft's to each wheel) is added to that
axle's wheels; with free-wheeling hubs that inertia counts only while the lever is in. The driven axle's limited-slip lock is sized from the torque that actually
reaches its carrier (gearbox output less what the transfer takes), not the full gearbox
torque.

A low range (`Transfer::low_range`: ratio and mesh efficiency) gives the lever a third place, `Low4`: both
axles coupled, and the reduction between the gearbox and both final drives. It multiplies the ratio the clutch sees
in every gear and in reverse, so the wheels' torque, the walking speed at idle, the rev match on a downshift and the
input speed of a gearbox without synchromesh all follow from it, and the engine unit takes the
reaction of the larger torque. The gears are taken as part of the engine unit and without inertia of their own. A car
without one has the two places in and out; asked for `Low4` it goes to `High4`. The lever's place changes at once,
at any speed: a real case wants the car nearly at rest for it, which is for the control that moves the lever to hold.

Steering (`Steering`): a rack, or on an axle with knuckles the drop arm's ball along its arc. Optional power
assistance (`SteeringAssist`) changes the torque the driver feels, not where the wheels go: the help grows with
the square of the driver's own torque up to a limit.

A plain trailing arm is a `SemiTrailing` with its axis square to the car.

### Who is aboard (`occupants`)

Each car's file says which front seats it has (`seats`; la Peperina's race trim has one) and
where its driver sits (`driver`: alone by default, on the side the car was modelled for), and
`CarFile::params_for` builds its parameters for any occupants. The default is the car as it was, to the bit.

- An occupant is 75 kg (`OCCUPANT_KG`; basis: the type-approval rating of the driver and
  of each passenger at the seat's reference point). La Peperina's race driver, with
  suit and helmet, keeps its own 80 kg.
- The mass is shared over the frame nodes round the seat, as each car's driver always
  was; the other seat's nodes are the same ones mirrored, which the mirrored frames allow.
- A driver on the other seat takes the default driver's place in the frame's mass list.
- A passenger is kept apart (`FrameDef::aboard`): `Car::new` sets the springs' free
  lengths for the car with its driver alone, at design height, and the passenger then
  loads them, so the car sits lower and leans to the passenger's side by what its springs
  and bars give. With a passenger, `CarInfo`'s design loads, preloads and ride frequencies
  describe the driver-only setting: a corner mass worked out from them is the driver-only
  mass.
- With a passenger `Car::new` settles longer with the brakes off (six periods of the slower
  axle's ride frequency, about 3 to 6 s of simulated time), because the springs have to move by
  the whole sag.
- A car still moving after its settling is given up to 3 s more to come to a stand (`CarInfo::stood_after`): wheels on trailing
  arms move fore and aft with the springs' height, and their tyres, wound up under the brakes, spring back. One that stands already
  is left as it is.
- When someone gets in, the car is rebuilt with its mass centre over the same ground point,
  so the body shifts sideways by as much as the centre moves in it (about 3 cm in la
  Paciosa).
- Simplification: the passenger sits where the driver's shares put the driver, mirrored, and
  the shares put an occupant's mass centre further outboard than a seat's middle: 0.439 m
  from the centreline in la Piera (0.27 m intended), 0.491 m in il Camoscio
  (0.35 m intended), 0.533 m in la Paciosa, 0.519 m in la Peperina, 0.40 m in the minibus,
  0.356 m in la Scheggia. The lean with a passenger goes with this distance: by the two
  stated intents it is overstated about 1.6 times in la Piera and 1.4 times in il
  Camoscio, likely overstated in la Paciosa and la Peperina, and the minibus's and
  la Scheggia's distances are those of a seat (no intended figure stated for these four). The
  passenger's shares are to be set from the seat's own point when the seats get one (the
  next stage, before a player can choose a passenger).
- Simplification: the occupant does not move in the seat, and the seat and belt have no
  compliance.

## Physics model

### 1. Frame FEM (`frame`, `fem`)

- 3D Euler–Bernoulli beam elements, 2 nodes × 6 DOF, 12×12 stiffness and mass matrices.
- A hand-authored, left/right-symmetric tubular spaceframe: 50–70 nodes, 130–180 steel
  tubes (nose frame, engine bay, footwell and scuttle, cockpit sides, transmission tunnel,
  rear bulkhead, rear suspension bay, roll hoop). Each panel is represented by a crossed
  pair of equivalent braces whose shear stiffness equals the panel's
  (`A = G t d³ / (2 E a b)` per brace), its mass lumped at its corners.
- Named nodes for every suspension pickup, spring top mount, engine and diff mount and the
  steering rack.
- Lumped masses at nodes (engine and gearbox, driver, diff, fuel, battery, radiator,
  body) so that the sprung mass, CG and weight distribution hit the targets.
- At start: assemble K and M, solve the generalised eigenproblem, discard the 6 rigid-body
  modes, keep the lowest elastic modes (default 6, capped at 150 Hz), mass-normalised.
  Sprung mass, CG and inertia tensor come from M.
- Checked by tests: bare frame mass 45–85 kg, torsional stiffness between the axle planes
  1500–6000 Nm/deg, exactly 6 rigid-body modes, symmetry.

A **unibody** (il Camoscio) goes through the same code path as a coarse equivalent beam
frame: about 30 node pairs at the places the loads go in (strut towers, subframe and
lower-arm pivots, engine mounts, leaf eyes and shackles, damper tops, sills, pillars,
roof rails, bulkheads), steel beam members standing for the sills, rails, pillars and
cross members, and the floor, bulkhead, apron, roof and quarter panels as steel shear
panels (the crossed equivalent braces above, sized from the sheet thickness). It is not a
panel-level model: the sections are sized so that the whole shell has the real body's
torsional stiffness (5500 Nm/deg, as above), and the lumped masses (engine and gearbox,
spare wheel in the engine bay, fuel tank ahead of the rear axle, seats, doors on their
hinge and lock pillars, driver, the shell's non-structural share) bring the total mass,
CG and inertias to the car's. Masses that sit above the floor (driver, seats) are split
between the floor nodes and the waist-height pillar nodes so that their mass centre is at
its height; the pillar tops are avoided, where such mass would load the greenhouse's
sway mode. Real stiffness and mass, one code path; the stiffness load case's node pairs
are part of the frame description.

The first elastic mode (about 12 Hz) is the front end swaying with the engine: the
115 kg engine and gearbox are lumped rigidly on their mount nodes, whereas in the car
they sit on rubber mounts (their own rigid-body modes in roughly the same range) and do
not load the front structure at that frequency. A measured trimmed body would show its
first global modes higher; the frame model cannot represent engine mounts, so this mode
is low by construction. The torsion and bending modes follow at about 14-18 Hz.

### 2. Chassis dynamics (`chassis`)

Mean-axis floating frame: nonlinear 6-DOF rigid body (position, unit quaternion, linear
and angular velocity) plus modal coordinates `q_i` with
`q̈_i + 2 ζ ω_i q̇_i + ω_i² q_i = φ_iᵀ f` (ζ ≈ 0.03). `f` collects every nodal force:
suspension link reactions, spring / damper / anti-roll bar mounts, engine and diff mount
reactions, gravity. Inertial coupling between elastic and rigid motion is neglected,
and the unsprung assemblies see the pickups' modal positions and velocities but not
their modal accelerations; so the energy including the modes' is not an invariant of the
model (the rigid-body model's is, checked by a test).

Pickup positions used by the suspension include the modal deflection
`r_p = r0_p + Σ φ_i(p) q_i`, so frame twist changes wheel loads and geometry.

### 3. Suspension (`suspension`): linkage with massless links

Each unsprung assembly is a rigid body located by pin-ended links to chassis pickups:

- **Front corner (×2)**: upright with 5 links (lower wishbone, upper wishbone, tie rod
  whose inner end moves with the steering rack); 1 generalised coordinate (wheel travel).
  Coil-over from the lower wishbone to the frame; a spring seated on the lower arm
  inboard of the ball joint (`coilover_second`) acts at the joint with its rate referred
  there, its reaction shared between its top and the arm's inner bush by the seat's
  lever ratio. With `spring_at: Upper` the same is said of the upper arm, and `damper` gives the
  damper, with the stops, its own two ends. The anti-roll bar couples left and right.
- **Rubber springs** (`CoilOver::rubber`, on any kind whose springs are the axle's `springs`): the
  unit's `rate` is the one under the given `load`, and the rate grows in proportion to the load, so
  the force goes as F = load e^(rate x / load), x the compression from the length under that load.
  Rubber cones are shaped to this, for one ride frequency at any load. The perch is set for the car at rest as a
  coil's is, the energy held is F load / rate, and the drawer's spring rate scales the whole curve. The rubber's
  own damping, creep and set are left out.
- **Rear de Dion (×1)**: axle tube carrying both rear wheels, located by an A-frame and
  two radius arms; 2 generalised coordinates (heave, roll). Two coil-overs.
- **Strut front corner (×2)**: the strut and hub are one assembly located by the lower
  arm (two links), the tie rod, and two *plane rows* that keep the top mount's chassis
  point on the strut axis. A plane row holds a chassis point in a plane fixed in the
  assembly (residual n·(p + R a − c), Jacobian [n, (c − p) × n], and its velocity-product
  bias in the acceleration balance); two rows with normals perpendicular to the strut
  axis make the point-on-a-line joint. Each row is a force direction at a frame pickup,
  so the top mount takes the strut's side load. Strut friction: the guide and piston
  bushes carry the side load (top-mount force times the lever ratios of the guide and
  piston from the wheel), and a Coulomb friction μ times their sum opposes the sliding
  speed along the axis, regularised below about 10 mm/s; it is added in a second pass of
  the assembly solve (one fixed-point step: the side load from the first pass).
- **Leaf-sprung rigid axle (×1)**: each leaf is replaced by its kinematic equivalent, the
  usual three-link one reduced to a link from a pivot a quarter of the way from the front
  eye to the axle seat, plus a wind-up link (the leaf's wind-up stiffness taken as rigid)
  and a lateral plane row (the leaves' lateral stiffness): 2 coordinates (heave, roll).
  The lateral row's chassis point is a blended pickup, the weighted mean of both eye and
  both shackle hangers (each leaf takes half the side load to its eye and shackle in
  inverse proportion to their distance from the seat), so on the flexing frame the side
  load reaches all four hangers. The leaf's spring rate acts at the seat towards a point weighted between
  eye and shackle by the lever ratio (so the eye and the shackle take their shares of the
  load), and inter-leaf friction adds a Coulomb force proportional to the leaf's load that
  only ever opposes the motion. The axle's stops act on the same line, each a unit of its
  own: the bump rubber on the body over the seat and the droop limit (the dampers' full
  extension); the dampers carry their damping only. The three-link equivalent swings the
  axle forward as it rises or drops far, away from or towards the dampers' tops, so a
  damper's length follows the wheel less and less (75 mm for 0.33 m of bump with one wheel
  up), and stops on the dampers let a hard landing carry the axle to the equivalent's
  kinematic limit (its front link upright, about 0.29 m of wheel travel with both wheels up,
  0.33 m with one): il Camoscio's fall off the Busa cliff did, in bump and then in
  droop. The stops' gaps keep their first contact at the wheel travel where they were met
  on the dampers (in heave); their rates are the parts' own, kept, so at the wheel the
  rubber is about 20 % stiffer than on the damper and the droop limit about 5 % softer.
  The droop limit's load goes to the leaf's eye and shackle hangers rather than to the
  damper tops, a stand-in for the dampers' full extension. The roll centre is at the hangers' mean height. When the axle
  tilts, its leaves twist, clamped to it and held level at their eyes: `leaf_twist` is that moment per radian, a pair of
  forces at the seats reacted at the hangers. Limit: a car whose file does not give it has leaves that twist freely, so it
  leans more than it would; il Camoscio's rear axle is one. The final drive
  sits in the axle (`DiffMount::Axle`), its offset to one side only in the axle's CG.
- **Steered leaf-sprung rigid axle (×1)** (`knuckle`): the axle above, with a knuckle at each end that turns about an
  inclined pin fixed in the axle. The steering is solved from lengths: the box places the drop arm's ball, the
  drag link's length sets the angle of the knuckle it holds, the track rod's length the other's. Each is where a circle
  about the pin meets a sphere about the far ball, in closed form, so there is no iteration; within a degree of the
  rod and arm in line the solve gives up and the car reports a linkage fault. Bump steer, roll steer and the wind-up's steer come out of
  the drag link's length as the axle moves, the two wheels' different lock out of the arms' angles, and camber, the
  wheel centre's way and the jacking out of the pin's lean. The wheels' loads act on the axle; what is left of them
  about the two pins goes by the track rod to the knuckle with the drag link and by that link to the frame node
  that carries the box, whose drop arm's share is the steering torque.
  The lock is the drop arm's travel, or a stop between each knuckle and the axle (`stop_deg`, optional). Without one the
  lock changes with the axle's place: hanging 100 mm, the test car's left lock grows to 38 degrees at the inner wheel. With
  one, the first knuckle to meet its stop ends the steering at any place of the axle, and the drop arm then moves with the axle.
  The driver holds the knuckles to the stop with just what the road asks; what the road itself pushes onto it the
  axle carries, and the hands are light (the least they need: a harder pull only presses the stop). Stop and rods are rigid, so while
  the road pushes towards the stop that load comes off the hands in one step as the stop is met and back as it is left: up to 17 Nm
  at the test car's wheel without assistance, sliding sideways at 7 m/s. How far past the stop the steering is asked to go is told (`Telemetry::rack_past_stop`): a real steering
  wheel ends there. A car whose rods do not reach at full lock, both ways, with its axle on its bump
  stops and droop limits is refused when it is built.
  Left out: friction in the box, the knuckles' inertia about their pins (so no shimmy) and their weight about them, play, friction and
  stretch in the joints and rods, the drag link's moment about the box's node in the frame's flexing, the shift of the axle's mass centre as they turn, and the half shafts'
  joints as anything but constant-velocity ones.
- **Transverse leaf front corner (×2)**: the kingpin carrier is located by the upper
  wishbone (two links), the tie rod and the leaf's half as its kinematic equivalent: the
  leaf, mounted at two points `±c` on rubber-padded supports it can rotate on, bends
  outboard of its mount (overhang `a`) as a cantilever (δ₁) and, between the mounts, the
  pack rotates at the support (δ₂, a uniform moment in heave). The eye's path shortens by
  ∫ w′²/2: 3δ₁²/5a for the cantilever's (uniform section), δ₂²/2a for the rotation and
  δ₁δ₂/a across, so it moves on an arc of radius a / (1 + 0.2 r²), r = δ₁ / (δ₁ + δ₂),
  about a point `pivot_fraction` of the way from the mount to the eye (3 % for la
  Piera: nearly the mount itself). Two links from that point, 0.1 m ahead and behind it,
  to the eye stand for the leaf's width (its in-plane stiffness taken as rigid). Rates:
  graduated leaves outboard (equal stress), the full pack between the mounts; heave
  rate per eye E n b t³ / (6a³ + 12a²c), roll rate E n b t³ / (6a³ + 4a²c) (in roll the
  centre span bends in an S, stiffer than the uniform bend). The heave rate is a leaf
  unit at the eye (with inter-leaf friction) pushing up from the near mount and pulling
  the far mount down in the overhang's lever proportions; the difference, half the roll
  rate less the heave rate, is a coupling of the two eyes' vertical travel reacted at the
  mounts and the crossmember: the anti-roll stiffness comes from the two-point mounting,
  with no bar. Separate dampers.
- **Four-link live axle (×1)** (`FourLink`): the axle tube with the differential and
  both hubs is one assembly located by four pin-ended links: two lower trailing arms and
  two upper arms angled inward from the body to brackets on the differential housing
  (no Panhard rod): 2 coordinates (heave, roll). The upper arms' angle takes the side
  load, and the four together set the axle's motion: the roll axis runs through the
  upper arms' crossing in plan, parallel to the lower arms in side view, so the roll
  centre and roll steer come from their heights; anti-squat and the pinion angle from the
  side-view instant centre of the lower and upper arms. With rigid links the axle cannot
  wind up under torque beyond what its travel gives (no bush compliance), so axle tramp
  is not represented. A coil spring sits on each lower arm between its pivot and the
  axle: a spring-only unit acting at the arm's axle end with the rate k f² (f the
  spring's lever ratio along the arm), its top a weighted point between the spring's top
  node and the arm's pivot node (weight −(1 − f)/f) so the body takes the spring's load
  at its seat and the arm's pivot its reaction. Separate dampers from the axle. The final
  drive sits in the axle (`DiffMount::Axle`).
- **Panhard-rod live axle (×1)** (`PanhardAxle`): the axle tube with the differential and
  both hubs is one assembly on four pin-ended links: a trailing arm a side under it, one
  link in the middle over it, which stands for the pair of near-parallel torque rods, and
  a Panhard rod across, given as it stands and not mirrored: 2 coordinates (heave, roll).
  The arms and the torque rods fix its fore-aft place, its pitch and its yaw, the Panhard
  rod alone its place across: the axle swings sideways on the rod's arc as it heaves, and
  rolls about a line parallel to the arms through the point where the rod crosses the
  car's middle. With arms and torque rods level there is no roll steer and no
  anti-squat. A real pair of rods lets the axle roll only by its bushes' give; what that
  adds to the roll stiffness is left out. Coil spring and damper stand on the trailing
  arm, each a unit at the arm's axle end with its rate times f² (f its lever along the
  arm, above 1 behind the axle), its top a point weighted between its own top node and
  the arm's pivot: the body takes the unit's force at its top and f − 1 of it at the
  pivot. The final drive sits in the axle (`DiffMount::Axle`).
- **Semi-trailing arm (×2)**: the arm, hub and wheel turn about the axis through two body
  pivots: three plane rows (normals x, y, z) hold the inner pivot, two with normals
  square to the axis hold the outer one on it (a revolute joint). Camber and toe change
  with travel by the axis' transverse and fore-aft components; the roll centre and the
  jacking follow from it (the contact point's path, its slope dz/dy the jacking force
  per unit side force at that wheel). The half shaft has joints and slides, so it does
  not locate the wheel; its torque is taken about the wheel's own axis (the joints'
  secondary couples left out). A coil spring (spring-only unit) and a separate damper.

- **Twist beam (×2 halves)** (`twist`): two trailing arms on body bushes, welded to a
  cross beam stiff in bending and soft in torsion. In heave both halves turn about the
  bush-to-bush line; in roll the beam twists about its shear centre, whose middle stays
  put, so each half turns about the line from its bush to the shear centre at the
  centreline. A half's orientation is `R(â_h, φ_h) R(â_b, φ_r)` about its bush; the two
  wheels' heights give `(φ_h, φ_r)` (2×2 Newton); the beam's twist is `c φ_r`, `c =
  |â_r − â_l|`. Camber and toe in roll come from where the shear centre sits: at the
  bushes the halves are plain trailing arms (the wheels lean with the body), at the wheel
  centres the axle is a rigid beam. Each half is an assembly with three plane rows at its
  bush and one coordinate; the accelerations come from the two-coordinate virtual-work
  equations (the forces between the halves do no work and drop out), the beam's torsion is
  an equal and opposite torque pair about the beam axis (`−K ψ dψ` exactly), and the bush
  forces from the whole axle's Newton–Euler balance, the share along the bush line split
  equally (statically indeterminate with rigid bushes). Coil spring and separate damper
  per arm; the torsion (with a bar inside the beam, if any) is the axle's anti-roll
  stiffness. The bushes' compliance steer, this axle's handling signature, is a
  quasi-static yaw spring of the whole axle about the midpoint of the bush line, `k_ψ = 2
  k_x (s/2)²` with `k_x` the bush's radial rate and `s` the bush spacing (`TwistPair::
  k_yaw`): each step the axle's tyres are evaluated once, the moment of their forces and
  moments about that point gives the steer `M / k_ψ`, and they are evaluated again with
  their wheel axes turned by it (the loop gain is below 0.01, so one correction is
  enough). It turns the wheels out of the turn under side force (oversteer), as plain
  round bushes do. Not modelled: the bushes' lateral and conical compliance (camber), the
  axle's mass in that yaw freedom, the arms' and beam's bending, and the frame's local
  rotation at the bushes (they move with their nodes, the axes keep their design
  directions). With `k_x` zero the axle is rigid at the bushes.

Torque steer on the front-drive car: the drive force acts at the wheel centre, so the
kingpin's offset there (58 mm on la Peperina, an estimate from the layout: 56 Nm
about the steering axis per kN of drive force) turns unequal drive forces into a steering
torque at the rack: unequal left and right traction (an open differential
with one wheel spinning, split friction, load transfer) is represented. Not represented:
the drive shafts' secondary couples from unequal shaft angles (the shaft torque acts about
the wheel's own axis; the shafts' lengths and joint angles are not described), the usual
main source of torque steer under full throttle on a straight.

Per derivative evaluation and assembly: Newton-solve the pose from the link-length
constraints (warm-started), get velocities from the same Jacobian, then a Newton–Euler
balance of the assembly with the link axial forces and generalised accelerations as
unknowns. Link forces go back to the chassis pickups (rigid wrench + modal forces). Camber
gain, roll centres, anti-dive, jacking and bump steer all come from the geometry. Links
are rigid: there is no compliance steer or camber from bushes, which on a real car adds
understeer (rubber-bushed strut lower arms and leaf eyes especially).

### 4. Tyres (`tyre`) and ground contact (`car`, `terrain`)

Pacejka Magic Formula (MF 5.2-style subset), combined slip with cosine weighting, load
dependent peak friction and cornering stiffness, aligning moment via pneumatic trail,
camber thrust, rolling resistance. Road-legal track-day semi-slick parameters: peak μ
1.30–1.45 at nominal load, peak slip angle below 12°, progressive fall-off to 82–92 % of
peak at 30°, rear clearly stiffer and grippier than the front (all checked by tests).
Transient: contact-patch slip states (relaxation-length behaviour at speed) in a form that
stays well posed down to standstill.

Rolling resistance is a Coulomb moment on each wheel's spin, capacity f Fz r_e (`car.rs`,
where `rr_cap` is set in the wheel loop), solved as a saturated constraint torque
together with the brakes, so it stops a wheel exactly and never drives it backwards; on
the car it acts as a force f Fz at the ground through the tread's longitudinal force.
The coefficient f is a `TyreParams` field, constant (no speed, pressure or temperature
dependence) and the same on every surface.

Surfaces: on rigid ground the terrain gives a friction scale that multiplies each
tyre's peak and sliding forces (`steady_mu`); the slip stiffnesses, the curve's shape and
the rolling resistance stay those of tarmac. On gravel, verges and dry grass the curves have a shape of
their own and a sticky tyre's lead does not count ("Loose ground" below). Ground that gives way is the loose-ground
model that follows.

#### Loose ground (`soil`, `terrain::Soil`)

The terrain answers `ground_near(x, z, y)` with a friction scale and, for ground that
gives way, a `Soil`: Bekker's pressure-sinkage values (n, k_c, k_phi), Mohr-Coulomb
cohesion and friction angle (c, φ), Janosi and Hanamoto's shear deformation modulus K,
Wong's unloading line (k_0, A_u), the sliding friction of steel on it, and the depth of
the soft layer. The default is rigid ground with the old friction scale, so the parking
lot, `Flat`, `Composite` and every road surface drive to the bit as before (la
Scheggia's regression hash and the self-test are unchanged). The ground remembers
nothing between passes; each wheel carries its own rut and dug-out depth as state of
the car (deterministic, re-simulated by replays).

Per wheel, with the undeformed tyre circle `pen` below the soil's undisturbed surface:

- *Sinkage.* The tyre flattens by δ (its radial rate `k_radial`), the flat sits at
  compression z = pen − dug − δ, the entry arc of the undeformed circle carries the
  soil's pressure up to the surface. δ solves k_radial δ = b (2 a p(z) + ∫ p dx over the
  arc), with p = (k_c / b + k_phi) z^n, b the tread width and a the flat's half-length
  (Illinois regula falsi on a 4-point Gauss rule, started near the wheel's last answer:
  a few evaluations a call, to a millinewton). A stiff tyre
  on soft soil stays round (Bekker's rigid wheel; the quadrature matches the exact arc
  integral within 0.5 %, Bekker's closed form within 10 % up to z = D / 20); a soft tyre
  on firm soil flattens (Wong's elastic mode). No separate inflation pressure: the rate
  holds it. A soft layer of finite depth over firm ground stops the flat at the layer.
- *Plastic soil.* Deeper than the wheel's rut (the deepest compression so far) the soil
  is pressed on its virgin curve and the rut follows at once; shallower it unloads and
  reloads along Wong's repetitive-loading line, one straight line for unloading and
  reloading, p = p_u − k_u (z_u − z) (Theory of Ground Vehicles, Eq. 2.54; Fig. 2.40: a
  sandy terrain's line nearly vertical, little rebound; reloading past z_u goes on along
  the virgin curve), k_u the line's average slope, which depends on the sinkage where
  unloading begins (p. 143; a vertical line is no rebound), k_u = k_0 + A_u z_u (Eq.
  2.55, p. 144) with Table 2.5's values, never above the virgin curve. Rolling
  on, the rut follows the present compression over one contact length of travel (fresh
  soil under the flat). A 3 kN wheel unloaded gets back 3 % of the work on the dry sand,
  12 % on the wet loam, 46 % on the sandy loam, 69 % on the clayey soil and all of it in
  the millimetre ruts of the firm wet sand: plastic only where the rut is centimetres
  deep. Only LETE sand's k_0 and A_u are tabled for a mineral soil; they are used for
  every soil (an assumption for the dry sand, UNVERIFIED for the loams and clays).
- *Slip sinkage.* Drive slip i = (ωr − v) / ωr digs: the total sinkage heads for
  f = (1 + i) / (1 − 0.5 i) times the compression (Lyasko 2010, the full factor, up to
  four at full spin). Applied as ground carried away from under the tread (`dug`). A
  shear plate's sinkage grows continually with shear displacement (Wong p. 150), so dug
  grows with the tread's slip over the soil, one contact length per e-fold within the
  last 2.5 mm (assumption; the bound below sets it otherwise), and falls back over one contact length of rolling as the wheel climbs
  out of its hole, against a resistance F_z dug / L that pays for the lift (the same
  regularised heading speed on both sides). Braked and locked wheels get none. Digging
  is held to what the soil can leave by: a layer 5 mm thick (a shear band, 10-20 grain
  diameters of a medium sand after Roscoe 1970 and Mühlhaus and Vardoulakis 1987;
  estimate for sand, a free value for the other soils, the same under every tread)
  dragged out of the back of the contact at half the slip speed. That bound sets the
  rate nearly always (whenever more than 2.5 mm is left to dig): a wheel spinning at
  10 m/s over a 25 cm contact digs down at most 10 cm/s, 15 cm takes about 15 m of slip
  travel. The dig speed is checked against no measurement (UNVERIFIED); without the
  bound the displacement law alone sank a wheel breaking loose at 1-2 m/s. dug is integrated with the car's state inside each step, so the ground under
  a wheel moves smoothly (a clutch dropped at full throttle on the dry sand: at most
  0.2 mm a step, no step-to-step sawtooth in the wheel loads; before, 2-5 mm in one step
  between steps and wheel loads jumping 250-830 N).
- *Motion resistance.* Compaction b k z^(n+1) / (n + 1) over the whole sinkage
  (compression plus dug: the tyre's front meets undisturbed soil to that depth). The
  soil's pressure on the tyre is radial, so this is a force through the wheel centre
  against the travel, not a moment on its spin; at rest the rut holds the wheel up to
  the same force, regularised over 0.02 m/s (a held car creeps, about 1 cm/s on a 10 %
  slope of dry sand). No longitudinal bulldozing: for a pneumatic tyre Senatore and
  Sandu (2011) and the AS2TM model (Harnisch et al., as the Altair soft-soil tyre
  documentation describes it) put bulldozing only on the tyre's side against lateral
  sliding; followed here, and the lateral bulldozing is left out. The tyre's own
  rolling resistance (a moment) stays.
- *Shear.* τ = (c + σ tan φ)(1 − e^(−j/K)) (Janosi and Hanamoto; Wong p. 145, Eq.
  2.56, where K is a third of the displacement at 95 % of the strength; the book gives
  this no-peak form as the one seen in loose sand, saturated clay and most disturbed
  soils). A share f of the contact (the tyre's `tread_soil`) shears soil on soil, up to
  τ_s = c + σ tan φ; the rest is rubber on soil, an interface without adhesion that holds
  0.95 of the soil's own friction, τ_i = 0.95 σ tan φ (`soil::RUBBER_ON_LOAM`; "Rubber on
  soil" below). Under the rubber the shear goes
  through the weaker surface: the rubber holds to the soil while the soil beneath
  deforms along its own curve, until that carries τ_i (at j = −K ln(1 − τ_i / τ_s), three K
  without cohesion), and slides at τ_i beyond (assumption: no slip at the interface
  below its strength; the rubber's own compliance is the carcass's, in series). Over
  the contact (the flat and the entry arc to the undisturbed surface, length L, the
  pressure even over it) at slip s (the slip velocity over the larger of travel and rim
  speed, so a spinning wheel's is the book's (ωr − v) / ωr; one K both ways) the shear
  displacement is j = s x (the linear form used by Baek et al. 2020; Wong's arc form
  reduces to it for a shallow arc): soil on soil H_s (1 − K / (s L) (1 − e^(−s L / K))),
  the rubber in closed form, slope H_s L / (2 K) at zero slip for both. Each wheel builds its shear from nothing: a sheared
  soil element unloaded and loaded again needs fresh displacement (Wong p. 150, Fig.
  2.50, dry sand), so a rear wheel in the front one's track carries no shear over. This
  replaces the Magic Formula under the same transient carcass
  (`TyreParams::transient_soil`). Tread factors (racing slick 0, no grooves by design;
  semi-slick 0.10, road radial 0.30, mud-and-snow 0.60) are estimates; on the dry sand they set the largest shear at
  0.51, 0.51, 0.51 and 0.52 of the load (its cohesion left out). For scale only (snow, not soil): groove width and
  angle moved a treaded tyre's traction by 3-11 % (Wong, Tables 2.8 and 2.9, after its
  reference 2.71), and on sand lug and block treads out-pulled smooth and rib ones from
  about 18 % slip (Shinone et al. 2010); the spread here, 3 %, is at the
  lower end.
- *Floor.* The body's contact points meet the soil's undisturbed surface and slide on it
  with steel's friction on that soil (sand 0.29, sandy loam 0.51, wet soils 0.20-0.25).

The soils (`SoilKind`) are rows of Wong, "Theory of Ground Vehicles", Table 2.3
"Terrain Values", verified against the book and against Schepelmann et al.,
NASA/TM-20250006958 (2025), Table 1: dry sand (LLL), LETE sand (for wet sand), sandy
loam 15 % (LLL), Rubicon sandy loam 43 %, clayey soil 38 % (Thailand), and Hanamoto's
sandy loam at 32 % (φ 11°, soft and greasy) for mud, chosen over the Thailand clay at 55
% (which carries about 270 kPa at 10 cm, so a tyre hardly sinks) and the WES heavy clay
at 40 % (sticky, c 20.7 kPa). The book's shear tests give one strength line for a sand
whatever the device (p. 147, Fig. 2.45), so c and φ serve a tyre. K from Wong p. 148
(about 1 cm firm sandy terrain, 2.5 cm loose sand, about 0.6 cm clay at maximum
compaction): dry sand 2.5 cm (cross-checked on a rigid track's shear curve, p. 146, Fig.
2.44(c), read off the graph), sandy loam 1 cm; interpolated and flagged: LETE sand 1.2
cm (the Chrono SCM demo's figure), wet loam 1.75 cm, clayey soil 1 cm (Iagnemma et al.
as tabled by Vattiata 2020, above the compacted limit), mud 2.5 cm (soft, disturbed).
K is held constant, as the book does (it may depend on normal pressure, in a way not
determined). The
scene's covers map onto them (`Surface::soil_of`): beach sand dry, 5 cm deep (wet: LETE sand),
scrub, woodland and orchards sandy loam (wet: Rubicon), wetland clayey soil (wet: mud).
Dry grass (meadows, bare earth, dirt tracks: the bake's default land) is rigid with
friction scale 0.50 (wet: Rubicon); gravel, shingle, ballast and verges stay rigid with
their friction scale (gravel: below); rock and paved ground are rigid. Scrub, woodland and orchards on
the loam are a choice (tilled orchard earth and the litter under scrub and trees taken
as soft; no car figure found for them).

*Grass is firm ground.* The sandy loam holds 0.10 to 0.34 of the load at 2.5 to 7.5 % of slip,
with no peak: less than dry grass over hard ground does. The published figures for that ground are
of a rubber tyre sliding on a firm surface, so dry grass is rigid with a friction scale. A body point sliding on it has
the body's own sliding friction, steel on asphalt (0.5, `BodyContact::mu`), as on every
rigid surface. The wet values published for it (water sprayed on hard ground) are left out: wet grass in the game stands for
a soaked field and takes the wet loam (a choice). `SceneTerrain::set_moisture` switches dry and wet
(nothing in the game sets it yet). Every scene soil but a dry beach's is taken as deeper
than a wheel can reach.

*Where every figure of the grounds comes from.* What makes a place easy or hard is its ground,
by type, the same rule everywhere. MEASURED: read in the source named. DERIVED: worked out from measured
figures. CHOSEN: ours, within a measured range. ASSUMED: nothing measured was found. "By eye" is read off a graph.

| figure | value | basis |
|---|---|---|
| packed gravel, of dry asphalt | 0.78 | CHOSEN, from the upper part of 0.54 to 0.87: 0.71 and 0.73 are Wong's gravel over his asphalt, peak and sliding (Table 1.2); 0.54 a table for gravel and dirt roads (Noon); 0.87 Wong's dry earth road. Its locked stops, 0.59 to 0.64 g, are inside the 0.53 to 0.64 g measured on a compacted gravel road from 40 to 80 km/h (Proctor-Parker and Stopforth, SATC; our working from their distances) |
| loose gravel, locked wheel, of dry asphalt | 0.66 | CHOSEN, the upper end: 0.48-0.54 over 0.82 on asphalt (Wong, Fig. 1.18, by eye); 0.48-0.57 g on 5 cm of crushed stone (Forkenbrock, Flick and Garrott, SAE 1999-01-1287, by eye; very wet for one of its nine cars) |
| dry grass, of dry asphalt | 0.50 | CHOSEN: 0.35-0.42 g (SAE 1999-01-1287, by eye; dry for eight of its nine cars); 0.36-0.38 on rye-grass over hard ground (Cenek, Jamieson and McLarin 2005) over 0.65 on asphalt, 0.55-0.58 |
| verge, of dry asphalt | 0.72 | ASSUMED, between packed and loose gravel |
| the most of a tyre that counts there | 0.85 | MEASURED on asphalt (Wong, Table 1.2, the middle of 0.80-0.90); that it is a limit off the road is ASSUMED |
| braking: sliding over peak, packed gravel | 0.92 | MEASURED (Wong, Table 1.2, 0.55 over 0.60); for verge and grass ASSUMED |
| braking: rolling over locked, loose gravel | 0.9, the rest over the last fifth of skid | MEASURED (Wong, Fig. 1.18, by eye); that a spinning wheel does the same is ASSUMED |
| cornering: scales as braking does | all four | ASSUMED, no figure for cornering on them was found |
| cornering: levels off without a peak | all four | ASSUMED, on one sentence about dry gravel; other sources disagree (below) |
| cornering: how soon it builds up | the tyre's own on asphalt | ASSUMED; on loose gravel probably too soon |
| dry sand: strength and sinkage | n 1.1, k_c 0.99, k_phi 1528, c 1.04 kPa, 28° | MEASURED (Wong, Table 2.3), another sand than the beach's |
| dry sand: shear modulus K | 2.5 cm | MEASURED (Wong, p. 148, and Fig. 2.44 by eye) |
| rubber on soil | 0.95 of the soil's | MEASURED on sandy loam ("Rubber on soil" below); for the other soils ASSUMED |
| dry sand: density thrown aside | 1540 kg/m³ | DERIVED: quartz 2648 x (1 - 0.42) = 1536, the pore space measured on another beach of fine sand (Coastal Engineering Manual, Part III-1, pp. 27, 28). A loose top may be lighter: 1320 at the 0.50 that natural sands reach. Loose sands in its table: 1430-1610 (p. 30) |
| dry sand: factor λ of the throwing law | 1 | the paper's own for wheels, in poppy seeds; for a tyre in sand ASSUMED (its other shapes: 1.1 to 2.8) |
| beach: loose depth | 5 cm | CHOSEN, deeper than what was seen (1 to 1.5 cm; below) |
| earth beside the Loop | sandy loam, 3 cm | the loam MEASURED (Wong, Table 2.3); that it stands for this ground, and the depth, ASSUMED |

Rock (0.7), ballast (0.55) and paint (0.9) have figures without a source. No figure is fitted to a drive.

*Off the road a tyre counts at most as a good road tyre.* On gravel, packed or loose, on a verge
and on dry grass the ground shears under the tyre, so stickier rubber is given no more than
the grip of a road tyre: the scale holds up to a peak of 0.85 on dry asphalt
(`terrain::ROAD_TYRE_PEAK`), and above it falls as 0.85 over
the tyre's own peak lengthways (`Ground::unpaved`, `Ground::mu_for`). One limit for all four keeps their
order for every car. The others (ballast, rock, traffic islands) scale whatever the tyre brings.

*It levels off* (`tyre::Slide::Levels`). On these four grounds a tyre does not keep asphalt's
curve. Lengthways, but on loose gravel (next), it falls beyond its peak to 0.92 of it.
Sideways it rises to its top without a peak and stays there: on dry gravel the curve "does
not reach a distinct peak and simply levels off" (Hsu, Laws and Gerdes, 2010; their measured
curve was not seen). The evidence disagrees. A thesis on a four-wheel-drive rally car (Croft-White,
Cranfield 2006, pp. 116-119, wet loose gravel) has the side force peak near 12 degrees and fall to about
0.64 of it near 30, but noisy, with the car driving and braking; its author warns that other gravels may do otherwise. On
tarmac the same method has it fall as far (4000 to 2500 N, pp. 112-114), further than our road tyres do (0.92
at 30 degrees), so part of the fall is taken to be the method's (our inference). Its simulations
(pp. 138-140) and those of Tavernini and others (2013, pp. 7-9), whose off-road curves level off, are
chosen shapes, not measurements. NOT READ: Coutermarsh and Shoop, SAE 2010-01-0374, which measured side
force on wet gravel and pea stone. How soon it levels off: il Camoscio's tyre is at 90 % at 8 degrees on packed
gravel and 6.5 on loose, since the stiffness stays and the top is lower. Tavernini and others say, after the literature
they cite, that ground soft against the tyre lowers the stiffness itself (p. 7): so loose gravel
builds up too soon here.

*On loose gravel a locked wheel holds the most* (`Slide::Ploughs`): it ploughs the stones up
before it. Wong's Fig. 1.18 (p. 28, a car tyre at 64 km/h), the middle of its band read by eye: 0.43 at
20 % skid, 0.45 at 60 %, 0.46 at 80 %, 0.51 locked. So a wheel that turns levels off at 0.9 of the locked
one (a little over the reading at 20 %), and the rest comes over the last fifth of the skid. ASSUMED: speed changes nothing. On 5 cm of loose crushed stone from 56 km/h nine cars (one of them on very wet stone) needed 25 to 30 %
more road with anti-lock brakes than with locked wheels (SAE 1999-01-1287,
pp. 3, 6, 10), more than the 12 to 21 % this
curve gives a wheel held at 10 to 20 % of slip.

What comes out, in g (a scratch probe, not a test: the highest sideways acceleration on a 30 m circle, clutch down
and faster and faster; every wheel locked from 50 km/h):

| car | packed gravel | verge | loose gravel | dry grass | sandy loam, deep |
|---|---|---|---|---|---|
| la Scheggia | 0.63 / 0.62 | 0.58 / 0.58 | 0.54 / 0.56 | 0.42 / 0.41 | 0.37 / 0.54 |
| il Camoscio | 0.57 / 0.61 | 0.54 / 0.57 | 0.50 / 0.55 | 0.39 / 0.40 | 0.47 / 0.57 |
| la Piera | 0.61 / 0.64 | 0.57 / 0.59 | 0.53 / 0.58 | 0.41 / 0.41 | 0.45 / 0.55 |
| la Peperina, slicks | 0.66 / 0.62 | 0.61 / 0.58 | 0.57 / 0.57 | 0.44 / 0.41 | 0.45 / 0.55 |
| la Paciosa | 0.57 / 0.60 | 0.53 / 0.56 | 0.49 / 0.55 | 0.39 / 0.39 | 0.47 / 0.56 |
| la Berta | 0.53 / 0.62 | 0.49 / 0.57 | 0.46 / 0.56 | 0.36 / 0.40 | 0.45 / 0.56 |
| la Gipippa | 0.59 / 0.64 | 0.55 / 0.59 | 0.52 / 0.58 | 0.42 / 0.42 | 0.48 / 0.57 |
| la Lepre | 0.59 / 0.61 | 0.55 / 0.56 | 0.51 / 0.55 | 0.40 / 0.40 | 0.47 / 0.56 |
| la Scatoletta | 0.58 / 0.61 | 0.54 / 0.56 | 0.50 / 0.55 | 0.40 / 0.40 | 0.47 / 0.56 |
| la Zeppa | 0.58 / 0.59 | 0.54 / 0.55 | 0.50 / 0.54 | 0.39 / 0.39 | 0.46 / 0.56 |
| la Codamozza | 0.56 / 0.60 | 0.53 / 0.56 | 0.49 / 0.55 | 0.39 / 0.39 | 0.46 / 0.57 |
| il Soffione | 0.59 / 0.61 | 0.56 / 0.56 | 0.52 / 0.55 | 0.41 / 0.39 | 0.46 / 0.56 |
| la Visiera | 0.61 / 0.62 | 0.58 / 0.58 | 0.54 / 0.56 | 0.42 / 0.40 | 0.43 / 0.55 |
| la Tozza | 0.63 / 0.62 | 0.59 / 0.58 | 0.55 / 0.57 | 0.43 / 0.40 | 0.47 / 0.55 |
| la Briciola | 0.56 / 0.61 | 0.52 / 0.57 | 0.49 / 0.56 | 0.39 / 0.40 | 0.46 / 0.56 |
| la Cassapanca | 0.54 / 0.60 | 0.50 / 0.55 | 0.47 / 0.54 | 0.38 / 0.39 | 0.47 / 0.56 |
| la Grintosa | 0.53 / 0.57 | 0.50 / 0.53 | 0.46 / 0.52 | 0.37 / 0.37 | 0.47 / 0.56 |

*A dry beach is loose only on top.* 5 cm of the dry sand (`terrain::BEACH_DRY`) over a
rigid bottom, wherever the cover is `Sand`; the wet beach stays the LETE sand, without a
bottom. A design choice: on dry sand without a bottom hardly a car pulls away (the
climbing tables below). Beaches dry from the top: van Rijn
(notes on wind-blown sand, leovanrijn-sediment.com, 2024) saw 10 to 15 mm of dry sand
after days of dry weather in February; about 30 mm on an upper beach is quoted from his
2018 note (read in a search result only, UNVERIFIED); 5 cm is deeper than either.

The sand below is damp and firm, taken as rigid. Bekker's law is for one even soil, and Wong
warns that a small plate's curve does not carry over to a larger contact on layered ground
(read in a search result, not in the book); no tyre model for loose sand over firm sand
was found. Tried in a scratch build with the damp sand as a second soil under a 3 cm layer, before the
rubber's 0.95 and the throwing (five cars): the tyres sink 1-5 mm deeper at
rest, roll with 0.005-0.013 g more loss, stop in 1-4 % less road and hold a bend within 0.01 g. The rigid bottom
is simpler, and nearly the same.

The tyre stands on the bottom with dry sand still between the two: the grip is the dry
sand's. A tyre's print is narrower and fainter than in deep sand and its sound a little higher,
as both go by the sinkage (nobody has listened to it yet).

*Dry sand drags with speed* (`Soil::thrown`; module notes of `soil.rs`, "Speed"). A
tyre throws the sand aside, a stress of λ ρ v² on its front (Agarwal, Karsai, Goldman and Kamrin 2021; λ and ρ: table above).
Without it the drag hardly changes with speed: il Camoscio 0.10, 0.10 and 0.11 of his weight at 10, 30 and
60 km/h; with it 0.10, 0.17 and 0.33 (a scratch probe, on 5 cm of the sand). Left out: the same force sideways, and the rear wheels running in the
front ones' ruts.

What comes out on the 5 cm (metres in 8 s of half gas from rest, first gear, by `m7-scene`'s `tests/beach.rs`,
which holds that every car gets going, again after its wheels have spun too; bend, stop from 50 km/h and
drag in g, the probe above):

| car | flat | up 5 % | up 10 % | bend | wheels locked | drag at 10, 30, 60 km/h |
|---|---|---|---|---|---|---|
| la Scheggia | 13.7 | 14.6 | 1.3 | 0.21 | 0.67 | 0.16, 0.22, 0.31 |
| il Camoscio | 33.4 | 24.4 | 11.8 | 0.34 | 0.64 | 0.10, 0.17, 0.33 |
| la Piera | 32.1 | 26.8 | 21.0 | 0.30 | 0.68 | 0.12, 0.20, 0.38 |
| la Peperina, slicks | 36.0 | 25.5 | 13.1 | 0.33 | 0.64 | 0.12, 0.19, 0.33 |
| la Paciosa | 32.7 | 22.2 | 8.5 | 0.35 | 0.63 | 0.09, 0.16, 0.32 |
| la Berta | 38.5 | 32.2 | 25.3 | 0.35 | 0.62 | 0.09, 0.15, 0.29 |
| la Gipippa | 45.7 | 35.8 | 26.1 | 0.37 | 0.63 | 0.09, 0.15, 0.27 |
| la Lepre | 40.1 | 29.4 | 16.3 | 0.35 | 0.63 | 0.10, 0.17, 0.33 |
| la Scatoletta | 38.3 | 28.8 | 16.7 | 0.35 | 0.63 | 0.10, 0.17, 0.33 |
| la Zeppa | 29.2 | 25.7 | 15.8 | 0.34 | 0.63 | 0.09, 0.15, 0.31 |
| la Codamozza | 40.0 | 29.6 | 16.8 | 0.36 | 0.62 | 0.09, 0.16, 0.33 |
| il Soffione | 39.0 | 31.2 | 20.3 | 0.36 | 0.62 | 0.09, 0.15, 0.28 |
| la Visiera | 44.0 | 31.2 | 31.1 | 0.29 | 0.64 | 0.10, 0.16, 0.28 |
| la Tozza | 37.5 | 34.3 | 27.0 | 0.32 | 0.67 | 0.11, 0.18, 0.33 |
| la Briciola | 36.6 | 25.3 | 14.0 | 0.33 | 0.65 | 0.11, 0.19, 0.37 |
| la Cassapanca | 41.1 | 32.0 | 19.1 | 0.38 | 0.61 | 0.08, 0.13, 0.29 |
| la Grintosa | 70.3 | 63.5 | 54.8 | 0.36 | 0.61 | 0.09, 0.15, 0.30 |

Up 10 % la Scheggia hardly moves.

*The locked stop on a beach is ASSUMED, not confirmed.* From 56 km/h it is 0.63 to 0.70 g, about as short as on packed gravel, and it follows from figures measured on something else: another sand's strength,
rubber on loam, and the throwing factor of wheels in poppy seeds. No published stop of a car on dry sand, and no
force of a locked wheel in sand, was found; Wong (p. 115) shows the wedge
of sand a locked wheel pushes before it, without a force. What it is made of, for il
Camoscio's 0.66 g from 56 km/h: about 0.46 is the sand's shear under the sliding tyre, 0.10 the pressing of
the rut, which a free wheel has too, and 0.11 the sand thrown aside, which fades with speed (0.56 g from
20 km/h). With the factor at 2.8 it is 0.77, without any throwing 0.56.

What comes out (tests `soil.rs`, numbers printed there). Motion resistance at each
car's static loads: dry sand 0.11-0.16 of the load, against the 0.30 published for car
tyres on sand (Wong, after Bekker): a miss, about half. What the model leaves out that
the published figure may hold: the figure is for sand at large, at unstated pressures
and sinkages; Bekker's theory counts the bulldozing of soil pushed ahead of the wheel,
which the pneumatic-tyre models followed here (Senatore and Sandu 2011, AS2TM) leave
out; his bulldozing formula, b (0.67 c z K_c + 0.5 z² γ K_γ) with Terzaghi's factors at
φ = 28° (K_c 24, K_γ 41) and a unit weight of 15.7 kN/m³ (estimate for loose dry sand),
gives 0.12-0.16 of the load at each tyre's own sinkage, tread width and static load
(4-7 cm, 0.10-0.22 m, 1.1-3.0 kN): of the order of the gap (an estimate of what the gap
could be, not added to the model; z² in it moves the figure by about 30 % per
centimetre, and the unit weight scales it). Also left out: the
lateral bulldozing of a wheel sliding sideways, the rut's side walls, and the
strength's dependence on speed. Sandy loam 0.05-0.07 and clayey soil similar, against 0.08 for
medium-hard soil.

Drawbar pull of one driven front wheel over its load, against slip:

| slip | 2.5 % | 5 % | 7.5 % | 10 % | 15 % | 20 % | 30 % | 50 % |
|---|---|---|---|---|---|---|---|---|
| la Scheggia, sandy loam | +0.06 | +0.13 | +0.20 | +0.24 | +0.31 | +0.35 | +0.38 | +0.37 |
| il Camoscio, sandy loam | +0.08 | +0.18 | +0.25 | +0.29 | +0.34 | +0.37 | +0.39 | +0.36 |
| la Gipippa, sandy loam | +0.11 | +0.22 | +0.28 | +0.33 | +0.38 | +0.40 | +0.42 | +0.41 |
| la Scheggia, dry sand | −0.07 | −0.02 | +0.01 | +0.04 | +0.08 | +0.11 | +0.12 | −0.01 |
| il Camoscio, dry sand | −0.07 | −0.02 | +0.03 | +0.06 | +0.10 | +0.12 | +0.10 | −0.07 |
| la Gipippa, dry sand | −0.03 | +0.03 | +0.08 | +0.12 | +0.17 | +0.19 | +0.19 | +0.06 |

On the sandy loam the best pull is 0.34-0.42 of the load, above the 0.11-0.33
measured for a car tyre on a loamy sand (He, Sandu and Osorio 2019, as cited by
Shokanbi et al. 2026): a miss. The measured pull peaks near 7.5 % slip, the model's levels off
from about 15 % and peaks near 30 %: a miss too. Against an
empirical fit to many tyre tests, Brixius's 1 − e^(−7.5 i) (1987, as given by Mason et al. 2018;
bias-ply tyres on agricultural soils rated by cone index, not sand: a check of the shape only), gross
traction builds up a little slower on the dry sand (la Scheggia, the slowest, 0.32, 0.41 and 0.66 of its value at 80 % slip
at 7.5, 10 and 20 %; the fit 0.43, 0.53 and 0.78) and faster on the sandy loam (0.48-0.62 at 7.5 %). In the
dry-sand records of wheeled vehicles collected by Mason et al. (2018) gross
traction is largest beyond 10 % slip. On the dry sand the pull
of one driven wheel is largest near 20-30 % slip, little more than what a
2WD car's undriven wheels need (0.11-0.16 each): most 2WD cars on the deep dry sand get 3 to 21
metres in ten seconds on the flat, the car's own figures agreeing (−2 to +5 %).

Climbing from rest: the steepest grade on which the best of a driver feathering the throttle against wheelspin and
three fixed throttles, 1st gear, gets 3 m up in 10 s. In brackets what the car's figures say: the best steady balance over slip of its driven
wheels' traction against every wheel's motion resistance at its static loads (the same
model's steady state, not a published figure). 30 % is the steepest tried. `climb_tables` prints this table and the next one.

| car | dry sand | wet sand | sandy loam |
|---|---|---|---|
| la Scheggia | flat only (1 %) | 20 % (24 %) | 10 % (19 %) |
| il Camoscio, lever out | flat only (1 %) | 15 % (26 %) | 10 % (19 %) |
| il Camoscio, lever in | 15 % (11 %) | 30 % (48 %) | 25 % (38 %) |
| la Piera | 5 % (2 %) | 25 % (28 %) | 20 % (22 %) |
| la Peperina, slicks | nothing (−2 %) | 15 % (25 %) | 10 % (18 %) |
| la Peperina, road tyres | flat only (4 %) | 20 % (28 %) | 15 % (22 %) |
| la Paciosa | flat only (−1 %) | 15 % (20 %) | 10 % (15 %) |
| la Berta | 5 % (2 %) | 20 % (25 %) | 20 % (19 %) |
| la Gipippa, lever out | 5 % (5 %) | 25 % (25 %) | 15 % (20 %) |
| la Gipippa, lever in | 25 % (19 %) | 30 % (50 %) | 30 % (42 %) |
| la Lepre | flat only (2 %) | 20 % (26 %) | 15 % (20 %) |
| la Scatoletta | flat only (2 %) | 20 % (28 %) | 10 % (21 %) |
| la Zeppa | flat only (0 %) | 15 % (21 %) | 15 % (15 %) |
| la Codamozza | flat only (0 %) | 15 % (26 %) | 10 % (19 %) |
| il Soffione | flat only (0 %) | 20 % (22 %) | 15 % (16 %) |
| la Visiera | 5 % (5 %) | 25 % (28 %) | 15 % (22 %) |
| la Tozza | 5 % (5 %) | 25 % (28 %) | 20 % (22 %) |
| la Briciola | flat only (−1 %) | 15 % (27 %) | 10 % (20 %) |
| la Cassapanca | flat only (1 %) | 20 % (23 %) | 10 % (17 %) |
| la Grintosa | 10 % (13 %) | 30 % (47 %) | 30 % (38 %) |

On the flat, metres in 10 s from rest:

| car | dry sand | wet sand | sandy loam | wet sandy loam | clayey soil | mud 15 cm on firm ground |
|---|---|---|---|---|---|---|
| la Scheggia | 6.4 | 92 | 58 | 44 | 4.3 | 0.0 |
| il Camoscio, lever out | 3.6 | 61 | 52 | 33 | 13 | 0.3 |
| il Camoscio, lever in | 32 | 68 | 68 | 65 | 48 | 38 |
| la Piera | 16 | 56 | 55 | 52 | 26 | 0.2 |
| la Peperina, slicks | 0.5 | 82 | 54 | 24 | 3.0 | 0.0 |
| la Peperina, road tyres | 6.3 | 94 | 70 | 54 | 8.4 | 0.2 |
| la Paciosa | 4.0 | 80 | 52 | 26 | 3.9 | 0.2 |
| la Berta | 11 | 64 | 59 | 38 | 7.9 | 0.4 |
| la Gipippa, lever out | 11 | 92 | 80 | 59 | 19 | 1.8 |
| la Gipippa, lever in | 55 | 104 | 102 | 99 | 63 | 55 |
| la Lepre | 8.1 | 92 | 59 | 35 | 7.9 | 0.3 |
| la Scatoletta | 6.5 | 73 | 60 | 37 | 6.6 | 0.2 |
| la Zeppa | 6.2 | 84 | 61 | 32 | 4.8 | 0.2 |
| la Codamozza | 3.2 | 79 | 51 | 26 | 6.2 | 0.3 |
| il Soffione | 6.6 | 77 | 67 | 39 | 7.7 | 0.2 |
| la Visiera | 21 | 96 | 85 | 55 | 12 | 0.2 |
| la Tozza | 15 | 106 | 84 | 56 | 17 | 0.2 |
| la Briciola | 3.8 | 90 | 56 | 29 | 4.7 | 0.2 |
| la Cassapanca | 8.0 | 92 | 60 | 31 | 5.4 | 0.5 |
| la Grintosa | 25 | 123 | 118 | 107 | 48 | 42 |

In deep mud no car moves: the cars rest on their floors. La Peperina on her slicks
is the worst of all on soft sand (no grooves, the heaviest wheel loads of the
front-drive cars); on road tyres she gets about as far there as la Scheggia. An open differential spins the wheel in the mud and leaves the one on firm
ground standing; on soft sand it spins the lighter side's wheels, which dig in, unless
the driver feathers the throttle.

**Rubber on soil** (`soil::RUBBER_ON_LOAM`). T. Yu's thesis (University of Pretoria, 2006,
chapter 6) measured a smooth rubber track element on three fields of sandy loam, and the soil's own strength
beside it. The rubber's friction angle was 33, 36 and 32 degrees where the soil's was 38.5, 37 and 30, so
tan δ over tan φ is 0.82, 0.96 and 1.08 (our working). The rubber holds the mean of the three,
0.95 tan φ, on every soil: for sand, clay and mud that is ASSUMED. The adhesion measured beside it (1.9 to
3.0 kPa, 3 to 4 % of the rubber's hold at 100 kPa under the tyre, 6 to 8 % at 50 kPa) is
left out.

With its wheels locked on deep sandy loam a car stops at 0.54 to 0.58 g (`locked_wheels_on_loose_loam`),
against the 0.60-0.65 Noon's table lists for loose moist dirt: a miss. No published cornering
figure on loam was found.

Limits: soils whose shear curve peaks and falls to a residual (firm undisturbed soils,
and organic terrain, Wong pp. 145-150) are given the no-peak curve; the ground has no
memory (a second pass finds fresh soil, the rear wheels do
not follow the front ones' ruts); the unloading values are the LETE sand's for every
soil (only published values found; unverified beyond a search snippet); the rate at
which a wheel digs and climbs out is one contact length of slip or travel (assumption),
the digging held to a 5 mm layer dragged out at half the slip speed (estimate, the same
for every soil), so in its first metres from rest a car pulls more on deep soil than it does once
dug in (la Gipippa, lever in, gets 4.3 m up 25 % of dry sand in 10 s, 7.4 m in a minute, and has
stopped by then; her steady figures say 19 %); the rubber holds to the soil below the interface's strength
(assumption);
no side walls of the rut and no lateral bulldozing; no lug thrust, no tread clogging,
no camber thrust on soil; no speed dependence of the soil's strength; the aligning moment keeps
the tarmac pneumatic trail; the tread factors are estimates, and the rubber's 0.95 is measured on one soil; the dry-sand motion resistance is about half the published car-tyre figure;
on sandy loam a driven wheel pulls up to 0.42 of its load, 0.11-0.33 measured on a loamy sand; la Scheggia gets 1.3 m up a 10 % slope of
dry beach in 8 s, where every other car gets 8 m and more.
A held car creeps (no static stick in the rut; the static hold is taken equal to the
rolling compaction resistance). The floor rests on the undisturbed surface: it neither
sinks into the soil nor ploughs it. Cost: the off-road step takes 1.28-1.55 times the
instructions of the on-road step on the same uneven ground (counted,
`crates/m7-physics/tests/data/step-counts.ron`). In time, measured on a loaded machine, it came down from up to 1.5-1.7
times to 1.0-1.25 when the tyre's deflection on soil was first searched from its last value.

Vertical contact is an enveloping model: radial elements across the tread and around the
contact patch sample the terrain height field, so kerbs, bumps and drop-offs load the tyre
progressively. Underbody points give a penalty contact (the HUD shows SCRAPE); the upper
frame nodes (scuttle, cockpit and rear top rails, roll hoop) do too, so a car on its side
or roof rests on its frame.

Out of the tread model's range (both added after a crash recording ended in NaN):
- *Sidewall.* From 35 to 55 degrees of camber (a car on its side or roof) the tread
  forces fade into plain sliding friction against the hub's motion at the contact point,
  which does no work on the wheel spin. The tread model's camber thrust and aligning
  moment (then nearly about the wheel's own axis) spun a wheel lying on the ground up to
  500 rad/s from nothing.
- *Rim.* The carcass bottoms out at 85 mm deflection; deeper, the rim bears as a stiff
  (1e6 N/m) sliding contact (friction 0.5). The rim passes at most 50 kN to the
  suspension (about 70 kN with the tyre, 45 times the static wheel load): a harder hit
  bends the suspension, a permanent set kept until the car is reset. Before, a car rolled
  onto one wheel at 185 km/h put 260 kN through it (69 degrees of frame twist in the
  linear frame model) and drove the linkage to its kinematic limit.
- *Wheel behind a face.* A wheel whose hub is under the ground straight above it, beside a
  steep face (a wall whose top is felt as ground, a cut bank), has gone in through the
  face, not down through the top: the top is not ground under it, and it is pushed back out
  across the face, by the same plane as the body's points below (`Model::behind_face`,
  `Model::face`). Its depth is what it would be on flat ground with that plane as the
  ground: the wheel's reach towards the face and the hub's depth behind it. The stiffness,
  damping, greatest force and friction are the tyre's and the rim's own, as each body point
  has the body's. What bent the suspension on the way in is taken off the tyre's depth too,
  so it does not push all the way out again, and in a second hit there is only damping until
  the wheel is deeper than after the first (a body point has not even that). The push acts
  at the hub, with sliding friction against the hub's motion that does not drive the wheel's
  spin, and without the soil's sinkage. A wheel only partly behind the face has the deeper of two contacts, the
  face's or the road's under the rest of its tread: one contact per wheel, a
  simplification, so a wheel all behind a face has no road under it. In a wall thinner than
  twice the hub's depth in it the nearest way out is the far side, as for a body point. A hub over the ground
  (any kerb, step, ramp, bank or wall top a wheel stands or rolls on) is untouched. Before,
  every radial element of such a wheel read its full length and the tyre and rim pushed it
  straight up the wall. Into the made-up town's 3.7 m wall at 14-46 m/s, head-on and at 45
  degrees (204 runs, the six cars): from about 20 m/s on cars were thrown up to 6.3 m, 66 ended
  tilted by more than 26 degrees (50 of them on their side or roof, over 70) and la Piera's
  physics failed in all 11 head-on runs from 26 m/s; now none fails, none ends tilted by 26
  degrees and the largest rise of the centre of mass is 0.75 m (la Berta).
  Left as it was: before the hub reaches the face the radial elements that meet it (70
  degrees either side of straight down, so from 0.94 of a radius off) push partly upward,
  and just under an edge (the face more than 3 times as far off as the hub is under the
  top) the top is still the ground.
- *Body on the ground.* Each underbody / upper-frame contact point passes at most 20 kN
  normal force into the frame (the crush strength of a tube node or the sump); a harder
  hit crushes that point, a permanent set kept until the car is reset (as the rim's).
  The set grows only while the point goes into the ground (its velocity into the
  surface), by all of its depth across the surface beyond the crush load's (20 kN at
  3e5 N/m: 67 mm): past the crush load the body folds at that load, however far (an
  assumption: one crush load for the skin, the node and the structure behind it). It was
  capped for a while at 127 mm (the plate travel of the 1973 US roof-crush rule, FMVSS
  216, taken as how far skin and frame member fold before the structure takes the load),
  with the comment that the point then bears on the structure behind; nothing did, and
  the depth past the cap was a constant 20 kN that gave back all its energy. Dropped on
  their roofs the cars bounced: the centre of mass rose again 2.3-3.8 m after a 10 m fall
  (table below); with all of it plastic, 0.06-0.96 m. The depth across the surface:
  straight down on level ground; beside a steep face of the height field (a kerb's side,
  the drop at a wall's foot, a bank steeper than 1 in 3) it is taken across a plane
  through the ground straight above the point and the face beside it (`Model::face`):
  the nearest place where the ground falls under the point, over 8 directions (stepping
  out from 1/64 of the reach, doubling, then bisected to 1 %, so a dip further out is not
  taken before a nearer one), then the same in the nearer of the two directions beside
  that one; the face is the line through the two places, and the push is square to it
  whatever way it lies on the map. (Taken along the nearest of the 8 directions, a face
  between them was pushed on up to 22.5 degrees off its normal, a sideways force along it
  of up to 0.38 of the push: a car driven square into a face 10-30 degrees off the map's
  axes slid up to 17 cm along it and turned up to 2.7 degrees, against within 0.3 cm and
  0.05 degrees of the square case now.) A corner, a face too short for both
  directions, or two places that do not lie on one straight face are pushed along the
  nearest direction. Near a corner the two places can lie on its two faces and still pass
  that check: the push then goes diagonally, up to about 15 degrees towards the second
  face. In a raised band thinner than about twice a point's depth in it (a thin wall's
  felt top, a narrow kerb), the nearest way out flips from one side to the other as the
  point passes the band's middle, and so does the push: no fix, as a point that deep in a
  band that thin has gone through it. The set is one figure per point, made along the normal it met and
  taken off its depth along whatever normal it meets next (a simplification: a dent made
  on the roof is felt again pressed into a wall's face). Before, any
  depth past 67 mm became a set, however the point got there: a car rolling down a grass
  bank slid its body points sideways into the slope and kept sets up to 0.73 m (the note
  at Cefalù). Within its crush load a point is pushed straight up by its depth straight
  down, on any slope. Past it, beside such a face, it is pushed back out across the face
  (along that plane's normal, by its depth across it, with damping and friction along and
  across the normal): the point has gone into the face, not under the ground on top of
  it. Pushed straight up by the face's height instead, a car's nose pressed a few
  centimetres into a retaining wall whose top is felt as ground (3.7 m over the grass at
  the Cefalù note) felt up to 20 kN per point upward, and cars driven into the wall at
  6-22 m/s were thrown 2-48 m up; across the face they stop against it (largest rise of
  the centre of mass 0.27 m; 0.91 m before the wheels were pushed back out too).
  Straight up within the crush load, on any slope, is not physics: it is kept for la
  Scheggia's regression trace, whose sill grazes a chamfered block's corner by 0.2-2 mm
  (pushed along the face's normal there too, its trace changed). So that the push does
  not jump at 67 mm (from about 20 kN up to a few kN sideways, beside a kerb), it turns
  from straight up to across the face in proportion from 67 to 133 mm (direction and
  depth; the width is a choice), which leaves the trace as it was.
  *Dropped on roof and side* (`tests/body_drop.rs`; the car settled in that attitude,
  then let fall from its centre of mass h over its rest height; the rebound is how high
  the centre of mass comes back over its rest height, the restitution the vertical speed
  it leaves the first impact with over the speed it came down with; dropped on their
  sides la Scheggia, la Piera and la Paciosa go over onto their wheels, so their
  side rebound is not a bounce; la Paciosa came after the dent's cap was lifted, so it
  has no capped runs):

  | car, h = 1 / 3 / 6 / 10 m | roof, set capped at 127 mm | roof now | side, capped | side now |
  |---|---|---|---|---|
  | la Scheggia | 0.18 / 0.42 / 1.66 / 2.80 m | 0.18 / 0.36 / 0.71 / 0.96 m | 0.22 / 0.54 / 0.95 / 1.55 m | the same |
  | il Camoscio | 0.12 / 0.25 / 1.17 / 2.35 m | 0.12 / 0.18 / 0.22 / 0.31 m | 0.23 / 0.39 / 1.03 / 2.03 m | 0.23 / 0.39 / 0.75 / 1.07 m |
  | la Piera | 0.13 / 0.08 / 1.32 / 3.79 m | 0.13 / 0.08 / -0.02 / 0.06 m | 0.25 / 0.66 / 0.90 / 1.26 m | the same |
  | la Peperina | 0.12 / 0.39 / 1.25 / 2.43 m | 0.12 / 0.17 / 0.29 / 0.18 m | 0.11 / 0.37 / 1.20 / 2.44 m | 0.11 / 0.20 / 0.26 / 0.19 m |
  | la Paciosa | not run | 0.06 / 0.01 / -0.04 / -0.07 m | not run | 0.20 / 0.59 / 1.12 / 1.43 m |

  Bands: restitution under 0.6 (found 0.19-0.58, the most from the side at 1 m, landing
  on the sidewalls), the roof rebound under 0.15 h + 0.2 m; no fault. Car bodies in
  crashes give back far less than 0.6: the bands are regression bands, not a figure.
  *Points on the outer skin.* Where the drawn body stands out past the frame's contact
  points, a car resting on its side or rolling drew its skin into the ground. Measured
  from our meshes (at rest on the physics' wheel centres; over 3000 directions, the skin
  vertex furthest past the contact points and the tyres' centre planes), and points added
  in turn at the worst (a node pair and an offset to the skin, `BodyContact::skin`; no
  new frame nodes, so masses and modes are as before; 24 pairs in all at most, 20 before
  the minibus): il
  Camoscio, 23.5 cm before, 7.2 cm left (front wing's top front corner, the front corner low,
  rear quarter's top rear corner, front panel); la Peperina 17.7 cm, 10.1 left (front
  wing's top corner, bumper's front top and lower corner, rear quarter's top corner);
  la Piera 9.3 cm, 5.6 left (rear wing's flare, front wing's lower front corner, rear
  wing's lower rear corner); la Paciosa 26.2 cm, 6.2 left (front wing's top front corner,
  rear wing's top rear corner, rear valance's lower edge, both bumpers' ends, the
  bonnet's front edge; to make room four of its frame points that lie 13 to 29 cm
  inside the others were given up: spring tower tops, scuttle ends, rear arch tops, C
  pillar feet); minibus 18.2 cm, 3.9 left (the roof's front edge over the windscreen, both
  bumpers' ends, the valance under the tail, the roof's front corner, the rear panel at
  the engine lid, the roof's crown by its two ends: 8 pairs). Il Camoscio and la
  Paciosa use 40 points (16 frame pairs and 4 skin pairs; la Paciosa 14 and 6), the most
  `MAX_UNDER` allowed before the minibus; it is 48 since, for the minibus's 16 and 8 (a bigger
  fixed array; only the points a car lists are visited, so the other cars' results are
  unchanged, la Scheggia's to the bit). La Paciosa's
  bonnet-edge pair is on the centreline, so its two points share one place: that spot is
  twice as stiff and carries twice the load of any other (40 kN), accepted as the bonnet
  edge's one point; the minibus's roof front edge and the two ends of its crown are the
  same. A skin point's force is applied at the skin to the body as a whole
  (its moment about the centre of mass is the skin's), but to the flexing frame at its
  node only, as a force without the moment of its offset (a simplification: the node's
  frame modes do not feel that lever, 0.16-0.48 m, and up to 0.57 m for la Paciosa's
  centreline pair). Door
  mirror heads get none (they fold or break away at a
  small fraction of the 20 kN a point carries): on its side the 4x4's stands 10.2 cm and
  la Peperina's 15.7 cm past the points. La Scheggia gets none: its nose cone's
  tip stands 34.5 cm past its points, the bodywork over the front suspension 20.4 cm, the
  rear wings 16.2 cm on its side; points at the first two each touched the ground in the
  regression's tumble and changed la Scheggia's trace.
  Before, a car tumbling over roadside walls at 100-140 km/h landed on a few frame nodes
  with up to 300 kN; the linear frame twisted up to 96 degrees and carried the suspension
  pickups with it, so wheel travel (measured in chassis axes) reached 0.5-0.6 m and the
  linkage went past its kinematic limit (a physics fault) while the coil-overs were only
  a few cm into their stops. The stops were not the cause: they hold the coil-over
  within 0.09 m of first contact in those crashes. (The de Dion's coil-over goes over
  centre at about +0.25 m of rigid-frame bump, ~0.16 m past its bump stop's first contact,
  beyond which the stop would push the axle further; not reached in any test.)

### 5. Engine and driveline (`engine`, `driveline`)

- WOT torque table vs rpm; closed-throttle friction and pumping; throttle → manifold
  first-order lag; butterfly part-throttle airflow; idle controller; fuel-cut limiter.
- **Turbocharger** (`turbo`, `EngineParams::turbo`; an engine without it is unchanged): two states in the RK4 step, the rotor's
  speed and the pressure between compressor and throttle, driven by the exhaust the engine makes at its throttle, speed and
  fuel, held by a wastegate at a pressure named for each engine speed. The engine's torque follows that pressure over the one its
  full-load table is for, so the lag and the speed at which the boost comes are results. The two states follow
  the state that `Car::state` gives and the regression trace hashes. Law, constants and format:
  `docs/superpowers/specs/2026-12-29-soffione-design.md`.
- Clutch, LSDs, the part-time transfer and brakes are **saturated constraint torques**
  (the transfer unbounded): the torque that would bring
  the relative speed to zero over a few ms, clamped to the current capacity, solved
  together by projected Gauss–Seidel. No stiff friction curves, no chatter at zero speed.
- Automatic clutch (default) with anti-stall and launch slip; a clutch pedal overrides.
  Sequential shifts with a torque cut and an automatic blip on downshifts.
- **Reverse goes in when the car stands** (`DrivelineParams::reverse_meshes`), one rule for every
  gearbox. Reverse is taken to have no synchromesh in any of our boxes (assumed for every car; the
  usual thing in the period): its wheels are pushed into each other, and a tooth must find its gap
  while they are. So the gearbox's output shaft may turn forwards at most by the gap over the time
  of the push, as for the dogs below. The gap is half a tooth pitch of a 44-tooth wheel (the mean of
  the four reverse wheels that the homologation forms of our cars give, 36 to 52 teeth; taken for
  every car); the 25 ms of the push are la Piera's dogs', an estimate; the input shaft is taken as
  standing. That is 2.9 rad/s, 0.5 to 1.1 km/h by the car; la Piera's own 14 rad/s are 2.5 km/h
  shifted by hand, and her assist pushes only within half of it, 1.3 km/h. Locked wheels stop the
  shaft while the car slides on, so the speed the shaft would have with the driven wheels rolling
  counts too, whichever is larger. A press is not lost for coming a moment early: the hand pushes
  the lever for 0.4 s (`DrivelineParams::reverse_push`: an estimate, la Piera's push by hand), in
  neutral with the clutch open, and reverse goes in as soon as the speed is under the limit (la
  Piera's assist first lets the gearbox input coast down, about a second from idle). Tried from 15
  km/h on a quarter and on half of the brake, on the level and up and down 10 %, a press is good in
  the twelve cars measured from 0.45 to 0.8 s before the car stands (a stop shorter than that: from
  its first moments); without the push it was 0.05 to 0.3 s. The 0.4 s begin when the lever has left
  the old gear, 0.08 to 0.2 s after the press (la Piera: at the press). After that the box stays in
  neutral, and the HUD says why. A shift up or to neutral ends the push, a shift down begins it
  anew. A press is one event here; a lever held for as long as the button is would be the better
  picture of a hand, and is left out. A forward gear while the car rolls backwards still goes in,
  except in la Piera, whose assist refuses it.
- **Gearbox without synchromesh** (`DrivelineParams::crash_box`; `None` is the
  synchromesh box above). Each gear is engaged by a dog sleeve; nothing
  matches the speeds but the driver. In neutral the gearbox input side (clutch disc,
  input shaft, layshaft cluster, free gears; 0.006 kg m² for la Piera, assumed) is a
  body of its own (`Gearbox::input_omega`), stepped once per step outside the RK4 stages
  (as the rest of the gearbox state; the state vector is unchanged): the clutch couples
  it to the engine as a saturated momentum exchange, drag slows it. The lever pushed
  towards a gear engages it only if the dogs' relative speed is below the gap angle over
  the sleeve's travel time (20 degrees in 25 ms: 14 rad/s); the engagement exchanges
  momentum between the input side (with the engine if the clutch holds it) and the
  driven wheels. Above that the dog faces clash. The torque at the dogs while they do is
  a **placeholder**: dog-face friction μ F r (0.53 Nm, `Telemetry::grind_torque`,
  `grind_rpm`) between the input side and the output for as long as the lever is pushed
  (0.4 s). The real clash is tooth-tip impacts at the dogs' passing rate, whose
  impulses are not modelled; the passing rate (dogs × relative speed / 2π,
  `Telemetry::grind_rate`) is given for the sound as the grind's intensity. Then the
  lever comes back to neutral (`ShiftPhase::NeutralHeld`; the next push starts from the
  gear before). The driver can also put the lever in neutral and hold it there
  (`Car::shift_neutral`), clutch or not, and push into a gear when the speeds match: a
  clutchless change with the revs matched engages. The game's assist
  (`CrashBox::assist`) shifts as a competent driver double-declutches: clutch out,
  neutral, clutch in and the engine brought to the new gear's input speed (closed
  throttle on an upshift, a blip on a downshift), clutch out, push only within half the
  tolerance, clutch in. It refuses, as a driver would, a downshift whose input speed
  would pass the limit and a gear against the direction of travel (reverse while
  rolling forwards, once the push of 0.4 s is over; a forward gear while rolling backwards), at the start
  and at every step of the change (the speed can change meanwhile), and gives up a change that has
  not completed in `change_timeout` (4 s): the old gear kept if it is still in,
  otherwise the lever held in neutral with the clutch released; the reason is in
  `Telemetry::shift_refusal` (1 over-rev, 2 a forward gear while rolling back, 3 time, 4 reverse
  while rolling forwards, 5 reverse while only the wheels turn). A new lever input cancels a
  change in any phase (back into the old gear before it is out, otherwise neutral held).
  Reverse asked for again is pushed for anew. La Piera's assisted changes take 1.6-2.1 s up
  (the engine has to slow by about 2000 rpm on its own friction) and 0.7-0.8 s down. With
  the assist off, a mismatched push grinds and is refused; selecting first at rest with the
  clutch pressed, or a hand-made double declutch, engages. Not modelled: the dogs' angular
  position (a matched push always finds a gap), the sleeve's axial dynamics, the impacts,
  gear wear.

### 6. Integration (`integrate`, `car`)

One flat state vector, classic RK4, fixed step 1 ms. Quaternion renormalised after each
step. `Car::step` is the only mutator. The app runs the physics in a fixed-timestep
accumulator at 1 kHz independent of the frame rate.

`Car::step` never panics. A step the model has no answer for (a non-finite state or
external force, a suspension linkage beyond its kinematic limit, where its pose solve has
no solution or its Jacobian is singular, a singular force balance) is refused: the state
stays as it was before it, `Car::fault()` says why and the car stays frozen until it is
reset. The app then shows "physics fault (...) - press R to reset here, Cmd+R to go back
to the start" (the keys as bound; Ctrl+R off the Mac; R alone leaves a car fallen into the
sea on the seabed), logs the last good
state once to stderr (position, velocity, attitude, wheel travel, contacts, crush) and
counts it (`SimCar::faults`; the selftest and every crash test require 0). This is a safety
net: the one case seen so far is la Piera fallen off the lot's deck at sea.

## Tests

`cargo test --release --workspace`. The physics tests cover the beam element against
closed forms, the frame (rigid modes, mass, stiffness, symmetry), RK4 convergence order,
tyre curves (symmetry, peak μ, fall-off, friction ellipse, transient), engine power,
driveline (brakes hold at zero speed, open vs locked diff, front drive, coupled axles
and wind-up, shifts, clutch take-up),
suspension kinematics against finite differences, terrain contact (kerbs, bumps,
platforms), and whole-car behaviour: settling and weight distribution, 0–100 km/h in
4.2–5.8 s, 100–0 km/h in 32–42 m, lateral grip 0.95–1.3 g, top speed 190–215 km/h,
60 s of abusive inputs without NaN, flex changing diagonal load transfer, and a set of
drivability tests (scripted "pad" and "clumsy" drivers) that require power oversteer to
be available but progressive and catchable.

`tests/camoscio.rs` checks il Camoscio against its period figures and plausibility
bands and prints the numbers (`-- --nocapture`): rest corner loads, CG, loaded tyre
radius, ride height and ground clearance; the values derived from hardware (coil and leaf
rates, the free length the spring seat implies, leaf stress, damping ratios, the strut
friction multiplier over travel, brake torques and their split at 0.85 g); that steering
right turns both cars right; the engine table against the factory chart (and power = torque ×
speed), 0–100 km/h and top speed, speed in each gear at the shift, braking from 100 km/h,
steady-state cornering (understeer gradient, roll per g, limit; narrow bands around the
current values as a regression guard, not a validation), bounce and pitch
frequencies, the kinematic curves of strut and leaf axle (camber, toe, track change,
roll centre; the turning circle as a consistency check, the rack travel being set from
it), energy (no gain over closed travel cycles without damping, rigid body; strut and
leaf friction only dissipate; the flexing body's energy only printed, see Chassis
dynamics), the transfer (lever in on a tight dry circle winds up and
needs more tractive effort; on a 20 % low-grip slope the car climbs lever in and slides
back lever out). These run on the fitted M+S
tyres; the same performance, braking, cornering and climb runs on the road set have their
own regression bands; one tyre test checks where both sets' curves peak across the car's
loads, another that the M+S set differs from the road set in
the stated directions. The unit test
`driveline_reaction_torques_close` checks that the engine unit's and final drives'
reaction torques plus the torques on the crank and the half shafts sum to zero, for the
front-drive car with the lever out and in (rear final drive in the axle) and la
Scheggia, and that the propeller shaft's power (its torque times its speed) is positive
and covers the rear half shafts' power, which a shaft torque of the wrong sense fails.

`tests/steered_axle.rs` checks the steered live axle and the low range on a made-up open 4x4 whose car file is
`tests/data/steered-axle.ron`: lock left and right, camber with lock and the wheel centre's place against the wheel turned about the
pin by hand; the steer with one wheel raised 100 mm against the drag link's length; the front leaves as the rear
ones turned round; energy with nothing damped, straight and at half lock, wheels still and spinning; self-centring and the
assistance; the steering torque against the work of the tyres' forces, coasting, driven and braked; the stops on the knuckles, with the hands' work in the energy; the turning circle
(11.56 m driven, a miss beside the real one's published 10.9); a lock out of the rods' reach refused; the push on the road and the walking speed in low against high; a gear change in low without synchromesh; the
file's round trip and its faults. The unit tests of `knuckle` hold the knuckles' rates against differences of
their angles and the linkage's forces to virtual work, and `low_range_reaches_every_part_of_the_driveline` in `car` the
half shafts' torque to the overall ratio and the reactions to zero.

`tests/piera.rs` checks la Piera the same way: rest state (mass, distribution,
corner loads, ride height, clearance, torsional stiffness, CG height, yaw index), the leaf
stress and rates and the coil rate from their dimensions, ride frequencies, brake
torques and line pressure, the engine against the published power and torque and its
friction as a mean effective pressure and the fall beyond the power peak, 0-80 km/h and
top speed (regression bands with the force balance printed; the top speed's engine speed
below the valve-float fade), the assisted changes' times, braking from 80 km/h,
steady-state cornering with the rear jacking force printed, the balance at three pairs
of pressures, lift-off and trail braking near the limit (printed; the cars' fault-free
running checked, spinning reported, not asserted), steering sign, bounce and pitch, the
kinematic curves of both axles (camber, toe, track, roll centre, the contact path's
slope) and the turning circle, energy (rigid body, no damping; the leaf's friction only
dissipates), the gearbox without synchromesh (matched engagement at rest, a refused
unmatched downshift with grinding then a hand-made double declutch, a refused clutchless
upshift, a matched clutchless change from the lever held in neutral, assisted changes up
and down without grinding, the assist's refusals of reverse while rolling forwards,
first while rolling backwards and over-revving downshifts at the start and during the
change, cancelling by the lever, the time limit), both tyre sets' curves and load
sensitivity and abusive driving. The unit test
`driveline_reaction_torques_close` includes it (transaxle on the body, crank along +X).

`tests/peperina.rs` checks la Peperina in both trims: rest state (mass against
the kerb mass, distribution, corner loads, ride height, clearance, ride frequencies,
torsional stiffness), the mass items against independent bands with the race
preparation printed item by item, both engines (the road one against its published power
and torque; the race one's VE model printed with the road engine's VE as its check, the
freer specification's power, and what the context figure of 151 bhp would need), the
front steering axis in both trims (inclination, caster, scrub, offset at the hub, the
torque-steer lever), 0-100 km/h of both against the published road-car figure and a
plausibility band, top speed against the published figure and drag (a known miss,
printed with the drag area it would need), braking from 100 km/h with the brake split
against the ideal and which wheel locks first at every pedal (a rear one fails), full-pedal stops from 100
and 80 km/h with the transient (no rear wheel locking before both fronts; the race car's
valve against its stab-stop rule), the suspension at the wheel (motion ratios, wheel
rates, ride frequencies, damping ratios, the roll stiffness split, roll centres and the
roll gradient they predict), a constant 40 m radius (understeer gradient, roll per g, limit,
lateral load transfer front and rear, the rear compliance steer per kN, the inside rear
wheel's lift) for both, lift-off on the circle at 0.90 and 0.95 of the limit against a
speed-matched reference (the same speed loss from an external force at the CG, no load
transfer), with and without a dab of brake (the overshoot band and the sideslip at 0.90
asserted, set before running), trail braking (printed), the inside front wheel's spin out of a hairpin
with the open differential, steering sign and turning circle, the kinematic curves of
both axles in heave and roll (the twist beam: no camber or toe change in heave, the roll
camber's fraction of a rigid axle's, roll steer, roll centre; the beam's torsion rates
printed), energy over the free-falling, spinning car's closed suspension cycles with the
beam twisting (no damping; strut friction only dissipates), the tyres' curves and the
slick's pressure dependence and abusive driving.

`tests/panhard_axle.rs` checks the Panhard-rod axle by itself, on la Paciosa's car with
such an axle in place of her own: its side travel in heave against the rod's arc, with
the rod either way round, its roll centre and roll steer against the rods' geometry, the
wheel rate against the spring's lever, energy conservation in the air and abusive driving.

`tests/paciosa.rs` checks la Paciosa: rest state (mass against the kerb mass, distribution,
corner loads, ride height, clearance, ride frequencies, torsional stiffness), the mass
items against independent bands, the engine against the published power and torque and its
firing intervals, the front wishbones' steering axis and curves (inclination, caster,
scrub, anti-dive, camber gain, bump steer, roll centre), the four-link axle's curves in
heave and roll (pinion angle, wheelbase change, anti-squat, roll steer, roll centre) each
against the geometry's own construction, the suspension at the wheel (wheel rates, damping
ratios, the roll stiffness split and the roll gradient by hand, the brakes' split against
the ideal), a quasi-static roll test (the whole car's side force at the sprung centre
of gravity of the car at rest, in three runs: flexible and rigid frame with the brakes
on, rigid frame with the wheels free; roll and each axle's transfer against a hand
estimate, asserted with the wheels free and reported as a miss with the brakes on, and
each axle against an accounting with the model's own roll and side forces, a consistency
check), 0-100 km/h, the quarter mile, top speed and
the gear speeds against the published figures (misses printed with the drag area the
maker's figure would need), braking from 100 km/h and the lock order, a constant 40 m
radius, lift-off and trail braking, full throttle out of a slow corner (the inside rear
wheel's spin, the open differential's equal drive forces), squat and axle wind-up in a
start and a stop (the squat against the load transfer and anti-squat, the rear wheels'
load difference against the shaft torque and the roll stiffness split), steering sign and
turning circle, energy over closed travel cycles of the free-falling, spinning car (no
damping; rigid body bounded against the energy stored in the springs, the flexing body
printed), the tyre curves and abusive driving.

`tests/handbrake.rs` pulls the handbrake on every car (la Peperina in both trims)
for two seconds at 30, 60, 100 and 140 km/h (il Camoscio and la Gipippa to 130, la Piera to 80, la Lepre, la
Scatoletta and la Codamozza to 100), in
gear with the feet off and with the clutch pedal down: both rear wheels stop within the
car's band and stay stopped, the front wheels keep turning with no more slip than
engine braking and drag give, and the slowing on the locked rears is printed and
bounded; then at 60 km/h with 30 % of the lock on, where the rears stop and the car
turns more than 120 degrees (the race-trim la Peperina with the production lever, its
outside rear turning on, is kept as a case of its own). Each drum car's torque is checked against the
linkage's figure and la Scheggia's against its set 900 Nm; il Camoscio with the
lever in, where no wheel locks; and the same pulls with 10 % less torque, printed.

`tests/regression.rs` drives la Scheggia through scripted manoeuvres (launch and
gears, braking, slalom, handbrake drift, uneven ground, a car dropped on its side, set-up
changes while driving; both engines, flexible and rigid frame) and compares a hash of
the full trace as raw bit patterns with a stored reference: refactoring must not change
a single bit. A correction of the physics goes in for every car alike and updates the reference, after a drive of
the old against the new that explains every difference (`AGENTS.md`, "Ground rules"; the file header says how).

Tuning to meet a test changes physical parameters, never adds fudge factors.

## App (`m7-app`)

- Parking lot ≈ 200 × 120 m: painted bays and arrows, raised islands with square kerbs
  (dropped kerb at one end of the long ones), low kerb strips, speed bumps, a loading
  platform with a ramp, light poles, shrubs, parked cars, a cone slalom and a cone
  circle. Cones are knockable app-side rigid bodies; poles and shrubs push back through penalty
  contact, and so do parked cars, which are pushed by it ("A parked car that is hit" below).
- **A cone against the car** (`cones`): the cone is a 0.50 m cone on a 0.17 m rim, so its
  flank leans back 18.8 degrees from the vertical. Each piece of the car's outline is a box
  from its lower edge (`CarShape::piece_y`: the body's sills or floor, the tyres from the
  ground) up, except ahead of the front wheels, where the body's lower edge is its front lower
  edge (the fifth figure of the piece: the drawn body's lowest point within
  0.17 m of the nose, the radius of the cone's base, between the front tyres' inner faces). The outline is measured from the car's model file ("The contact
  outline" below). It meets the cone with a face (a rim point or the tip inside the box,
  pushed out through the nearest side or the underside) or with a lower edge on the flank (the
  flank's normal at the edge's deepest point). A bumper edge above the base therefore presses
  the cone away and slightly down, and the force acts where the two meet: no lift of its own
  and no fixed lever. Each contact is a spring and damper of 25 Hz and a damping ratio of
  0.40, a restitution of 0.26 (estimated 0.2-0.5 for a hollow PVC cone on a bumper) while the
  wall holds. The wall is elastic-plastic: where the springs' sum would pass the load it folds
  at, 819 N (classical buckling of a thin conical shell with a flexible PVC wall of 25 MPa and
  3 mm, both estimates; the same formula gives 330-2900 N over their ranges), the overlap past
  it is a fold, its work is lost, and on the way out the springs give back only what is left
  past the fold; the fold springs back once the car is off the cone. So a gentle hit bounces
  the cone off and a hard one folds it and carries it along. Measured
  (`sim::tests::cone_hit_square_figures`, hit square, every car with the outline of its file): at
  20 km/h the cone leaves at 1.16-1.38 times the car's speed (a restitution of 0.16-0.38), at
  40 km/h 0.92-1.20 times, at 60 km/h 0.76-1.02 times (the minibus: 0.53). It rises at most 0.07 m.
  Fast hits, measured the same way at 90 and 120 km/h: the cone crosses the car's way at no
  more than 0.10 times its speed (no sideways pop), rises at most 0.24 m, reaches 0.51-1.08
  times the car's speed at 90 km/h and only 0.45-0.58 times at 120, and ends behind the stopped
  car (at 90 km/h la Scheggia's 20 m and la Piera's 4 m ahead of it). One hit is out of line:
  ahead of the minibus at 120 km/h the cone tumbles, strikes the ground 0.28 s after the hit and its
  spin throws it 2.2 m up. Limits: the rear of the box still reaches down to the sills; the
  fold is plastic only during one contact and has no shape (the cone keeps its own); and the wall's load stays 819 N however far it has folded. A
  real cone folded flat is solid against the bumper, but here the overlap a hit needs to bring
  the cone up to the car's speed grows as the square of the speed (v^2 / 2a, a = 819 N / 1.2
  kg = 680 m/s^2: 0.20 m at 60 km/h, 0.46 m at 90, 0.81 m at 120), past the cone's own depth
  along the push (0.13 m square at 0.3 m up). So a fast hit passes partly through the nose:
  the cone sits up to 0.17-0.35 m inside the car's outline beyond what its wall could fold at
  90-120 km/h, up to 0.21 m at 60 km/h, up to 0.11 m at 20-40 km/h and none there on la
  Scheggia and la Peperina (`Cone::overlap_past_fold`, the cone's chord along the push less its
  two walls). Stopping the fold at that depth and taking the rest as a rigid impact was tried
  and measured, with the outlines as they were before they came from the models: it brought the
  120 km/h cone to 0.51-0.84 times the car's speed but left 0.12-0.31 m of overlap (a deep
  overlap pushes the rim points out through the nearest face of the box, which can be its
  underside or its rear) and changed la Paciosa's and the minibus's hits at 20-40 km/h, so it is not in.
- **The lot's parked cars** are the road scenes' parked vehicles (`vehicles`, drawn from
  `parking_view::mesh`, merged into one body and one glass mesh: two draw calls for all of
  them). Their colliders are the boxes the old stand-ins had (1.84 × 4.24 m, nose into
  the bay; `layout::PARKED_HALF`), kept, so a drive that hits one meets the same
  box; how the car hit then moves goes by its kind's own figures. Only the kinds that fit that
  box are parked here (`lot` in their `car.ron`):
  il Bus (1.72 × 4.28 m) and la Paciosa (1.70 × 4.34 m) and la Lepre
  (1.59 × 3.89 m); each stands with its tail on the box's aisle end, the only end a car
  can reach, so a hit from the aisle lands where the body is. At the far end, against
  the kerb or wall, il Bus's nose reaches 4 cm and la Paciosa's 10 cm past the box
  (0.18 m short of the kerb) and la Lepre's stops 0.35 m short of it; the
  box's sides are 6 to 12 cm beyond the bodies (about the mirrors). Il Camoscio and
  la Piera, 0.85 m and more shorter than the box, are left out. Kind and colour come
  from a hash of the car's number (`lot_vehicle`), not from the lot's random sequence,
  which is unchanged. The Test Yard's two cars of the reversing challenge are drawn the
  same way on their unchanged boxes, the tail on the box's end towards the line the
  driver reverses from; there the far end is open asphalt, so a van's nose shows 4 cm
  past its box and a saloon's 10 cm. On `low` (the lot in its mid detail, `lot` in `assets/quality.json`) each
  car is its body with its glass drawn opaque and dark, in the body mesh
  (`parking_view::append_low`), as on the road scenes.
- **The ground's look** (`ground_look`) is made in code from the road scenes' tools
  (`blend::hash`, `road_view::value_noise`, vertex colours): no textures or pictures. The lot's
  asphalt is an indexed grid of nodes every 0.75 m (every 0.15 m across the straight
  wheel paths), tones from value noise at 26, 6.5, 1.7 and 0.75 m (each layer's lattice
  turned by its own angle, so no blot lines up with the axes); bays bleached towards
  the stone colour; the one-way loops' drive lines as a stadium per half of the lot, with
  two wheel paths a half track (0.70 m) either side, a wider spread of passes and a faint
  oil band between. Laid over it, 1.2 to 2.2 mm up (under the paint's 4 mm): ten
  sharp-edged repairs in newer asphalt with sealed joints, a newer pad under the cone
  circle; over those, sealed cracks (none in the repairs), oil stains in about half the
  bays (where a car parked nose-in has its engine), and black tyre marks round the
  circle, through the slalom and in short braking pairs, as one mesh drawn blended:
  dark in the middle, clear at the rim (vertex alpha), so where marks cross both show.
  The paint is cut into half-metre pieces, each worn to its own degree towards the
  ground under it (`lot_under`: the pad, a repair or the grid), most in the wheel
  paths. On the training area the yard (rolled gravel, wheel
  lines along a service track past the lanes' starts and in from the gate) and the flat
  strips are grids too (1 m and 0.4 m); every other piece is its physics triangles cut
  by halving their longest edge (to 0.7 m on soil, 1 m along the ruts, 1.2 m on
  concrete) in their own planes, so the drawn surface is still exactly the physics one
  (`subdivided_pieces_lie_on_the_physics_surface`). Each surface has its own tone and
  grain (`surface_colour`; told apart by their mean colour in
  `surfaces_are_told_apart_by_their_mean_tone`), darker in the wheel lines; stones on the
  gravel strip (1.2 a square metre) and a few on the yard are small three-sided
  pyramids 2 to 5 cm from centre to corner. The Test Yard uses the
  same looks (`surface_colour` with no lane wear, `place_piece`): the yard's asphalt is
  a grid of the lot's asphalt tone (`asphalt_tone`: one asphalt for the lot, the yard
  and the training area's asphalt) every metre and on every piece edge, its wet pad the
  same asphalt darker with standing water in the hollows. The Scrub Loop is drawn as a
  low-poly dirt circuit (`circuit_view`, `ground_look::loop_tone`, `loop_land`; look
  only, the tyres feel the field's own grounds): its field's triangles flat-shaded, so
  the land shows its facets, each facet off the ways a shade lighter or darker by its
  normal and steep faces (a cut's bank, a windrow's side) barer (`loop_bank`). The track
  is packed earth, ochre and tan where dry and red-brown in long damp stretches
  (`loop_earth`), with a darker worn line that keeps to the inside of the bends, two
  wheel tracks in it, and paler dust over the last metre and a half to the edges; each
  stretch's own ground eased in along the way (the ford's damp bed and its muddy water,
  the damp loam after it, the bowl's pale sand, the ruts dark in their bottoms with the
  earth pushed up paler beside them, the whoops pale on their crests and dark in their
  hollows, the Trial's bog and its climb's loam). Its land is dry straw-coloured grass
  with olive and green patches, bare stony soil here and there and faint old tracks,
  with a fringe of worn bare earth 1 to 4 m wide along the ways, its edge broken by
  noise; past the land's wandering outline it is the very colour of the grass beyond the
  bounds, so no edge shows. The windrows are the track's earth graded up, lighter and
  drier, with clods (`windrow_dirt`), grass creeping onto their outer side; a berm's
  face is half track earth. Every tone runs on across the edges it meets, so no line
  shows where two grounds join. The view cuts a triangle into smaller ones in its own
  plane for these colours, so the drawn surface stays the physics' own. The cells under a
  piece's edge are coloured alike. Other pieces' triangles are cut to 1 m (gravel,
  scrub, logs; 1.2 m asphalt) or 0.7 m (soil). All tones are chosen by
  eye. The marks are look only: the
  physics ground is unchanged. The flat grids, the details and the paint cast no
  shadow. Size: the lot's grid about 122 000 triangles, laid over it about 3 000 and the
  blended marks about 26 000, the parked cars 75 000 (54 cars); the area's flat ground
  about 220 000, its pieces, stones and labels about 99 000 (`ground_mesh_sizes`); the
  Scrub Loop's ground about 264 000 and what stands on it about 31 000
  (`circuit_mesh_size`; the lap before drew 46 000 of flat land and 389 000 more), the
  Test Yard's flat asphalt about 59 000 and the rest 11 000 (`yard_mesh_size`; the entrance board 3 300), its guide marks 6 500. On `low`
  the grids are coarser (lot 1.5 m, training yard and Test Yard 2 m, strips 1 m, pieces
  cut to 2 m), with no stones, no blended marks, the Scrub Loop's ground as the physics
  has it (about 115 000) and no bushes on it:
  the lot's grid about 21 000, the area's flat ground about 45 000 and the rest 35 000,
  the cars 1 300 (as boxes then); the lot's whole world then 298 766
  (`lot_scene_triangles`, 1 234 under the 300 000 target of the time). Before, the lot's ground was a few hundred triangles, its
  stand-in cars about 13 000, the area about 14 000, the loop 37 000 and the yard 2 000.
  The places' pieces, stones and labels are one indexed mesh (about 254 000 triangles
  on 163 000 vertices before the lap before this Scrub Loop had its motocross look,
  378 000 on 226 000 with it; unindexed they were three vertices a triangle; the Scrub
  Loop's ground is now a mesh of its own, `circuit_view`, and these figures were not
  measured again), their normals smoothed across creases
  under 35° (`meshes::indexed`: a bumpy piece such as the twister no longer shows each
  physics facet); the triangles lying flat within 15 cm of the land's level are a
  second mesh that casts no shadow, so only about 151 000 cast. The parked cars are
  indexed too (159 000 vertices for 78 000 triangles). Nine more draw calls in the main
  pass than before (the lot's grid, details and marks, the cars' body and glass, the
  places' flat ground, their lying pieces, the yard's guide marks) and one more shadow
  caster (the cars; the paint casts none). Offscreen at 1600x900
  (`--screenshot --frames 3000`, two readings a view, the build before and this one in
  turn, the machine at a load of 11 to 20 with other work on it, so a reading varies by
  some 10 %): on `high` in the lot 228-234 fps against 304-307 before, over it 207-222
  against 276-306, at the training area's gate 197-199 against 289-294, over the area
  220-221 against 263-280, at the loop's start 221-237 against 242-259, on its hill
  259-262 against 256-267, at the yard 202-253 against 232-267, at its slalom 230-231
  against 228-242: at worst about 1.7 ms more a frame (the training area). On `low`
  236-264 against 235-286 at the same places, the yard 214-229 against 240-263: within
  the noise but at the yard (about 0.4 ms). All well above 60. Not measured in the
  browser.
- Car: flat-shaded low-poly roadster body (nose, cycle wings, rear wings, roll bar,
  driver's helmet), wheels, visible suspension links. Body solid / translucent / frame
  only; frame tubes drawn deformed and coloured by strain, at their true size (the
  ×20 / ×100 exaggeration of the first versions is gone).
- Skid marks, tyre smoke, synthesised engine and tyre sounds.
- Cameras: chase, cockpit, orbit, top-down. Reversing, the chase camera turns round the car
  and the cockpit's driver looks back (`camera.rs`: `ReverseWatch` decides from gear and
  speed, each view's `CamState` carries its swing). The look back is a seated body's
  (`cars::LookBack`, every car's the same so far; `camera::cockpit_seat` carries the eye point
  through it): the hips fixed in the seat, a spine of 0.52 m leaning back 20 degrees with the
  seat up to the base of the neck, the eyes 0.10 m ahead of that and 0.15 m above. The trunk
  twists 45 degrees about the spine, bends 10 degrees towards the middle and comes 6 degrees
  off the backrest; the neck turns the head 70 degrees; the eyes turn 35 in the head and hold
  the look at its usual angle under level. Twisting about a raked spine tips the shoulders
  towards the turn; the neck rights the head but for a quarter of that tilt. What comes out:
  the view 148 degrees round, the picture tilted 5 degrees, the eyes 0.09 m back, 0.19 m
  towards the middle and 2 mm lower, to the side away from the door (read from the side the
  eye sits on). The turn takes 1.6 s (`camera::LOOK_S`; at the chase swing's 0.7 s the owner
  found it sickening): the eyes over the first 35 % of it, the neck from 5 to 75 %, the trunk
  from 20 % to the end, each with zero speed and acceleration at its ends; the view turns at
  under 250 deg/s. All of these figures are estimates (range of motion, rounded sitting
  dimensions, shares and the righting by eye), none measured on a driver. La Peperina's
  harnessed driver is given the same turn, more than the belts would allow: a liberty taken so
  the view is of use. The cabins were built for the view ahead; for the view back il
  Camoscio's model has its rear lined all the way round, la Peperina's has no panel behind the
  tailgate's glass and its frame lined, la Piera's shelf and la Paciosa's were moved to the
  glass's foot. A test casts the picture's rays from the turned eye (half-way and all the way)
  and counts those that reach the outside through painted metal (`car_view::tests::
  looking_back_no_cabin_is_see_through`: 2 of 14,400 at most).
- **La Piera's cloth roof** is in her model file, closed, folded and on its way, and the game moves
  it (`opening_roof`): 0.6 s from closed to folded, eased at both ends. The cloth lies on the roof
  over the hole in her body, 0.42 m ahead of the middle of her footprint to 0.34 m behind, and folds
  up in three at the rear. Its front edge goes back evenly and the folds grow evenly, so every
  corner goes in straight lines that bend only where the front edge takes a row of the cloth with
  it, and where the bar along that edge has its full thickness: a shape key at each of those five
  places and one at the end have the whole movement. Under the open roof
  each point of the cabin is brightened by the share of the sky it sees through the opening (its
  form factor), up to 2.5 times: the full sky's gain is an assumption. The opening the light is
  counted through ends 0.34 m ahead of the middle, 80 mm short of the hole: as it was before the
  cloth moved into the file, and about a tenth less light than the hole would let in.
- HUD: speedometer and rev counter as twin dials with the gear, a clock (the sky's time
  and date, set in place) and an inclinometer, pedal bars, SLIDE, CONTACT and SCRAPE tags, and a minimap (below). The key help (`help.rs`) is an
  egui card over the dimmed view, built from a table of sections, so the in-game list is
  the one place the keys are documented; rows of remappable actions show the keys bound
  now (`m7-controls/src/keymap.rs`, edited in the drawer's Keyboard tab, saved in `controls/keyboard.json`), and rows
  of fixed keys those of the keyboard's file.
- Input: keyboard and gamepad through an input-shaping layer (speed-sensitive steering
  rate, optional aids); steering wheel and pedals mapped 1:1 with force feedback. The
  gamepad's stick is a road-wheel angle, centred = wheels straight: with aids on its end is the angle of the car's
  best cornering at its speed, with aids off a share of full lock that falls with speed down to the car's top speed, and against a slide it reaches further by the
  tail's angle. The brake's trigger is the whole pedal; with aids on it stops short of a second
  locked wheel, in a bend without the one that hangs. See `car_grip.rs`, `m7-controls/src/shaping/gamepad.rs` and docs/manual.md, "Gamepad".
- Setup drawer (egui), telemetry plots with a 5-minute replay, the drive recorder
  (`telemetry.csv`; position, scene, road station / offset and contact force appended
  after the physics columns, read by `7m --where`), and the optional control channel for
  `m7-mcp` and the tuning page in a browser (`control_web.rs`).
- Setups: user files in the setups folder, plus built-in ones in the cars' folders
  (`assets/cars/<key>/setups/*.json`; a user file of the same name wins). The built-in `road` (stiffer
  front spring, less rebound damping, more front brake bias) was chosen with a headless
  evaluation on the Tusa - Cefalu road (`road_eval.rs`: ride CV and bump-stop time, downhill braking
  and lock order, bend limit speeds, step steer, lift-off, apex throttle, brake-and-turn,
  verge, the whole route); `road_setup_beats_default_on_the_road` keeps it ahead of the
  default. A real-road scene loaded on the default setup shows a one-line hint, never
  an automatic switch.

### The turbocharger's sound (`audio/turbo.rs`)

The physics' own rotor speed and pressure drive it, so the lag is heard as it is. An engine without a turbocharger sounds the same,
sample for sample (a test holds it to hashes from the code before, on a Mac with Apple silicon, where they were made).

- **Whistle**: a tone at the rotor's turns per second (1467 Hz at 88,000 rpm), a weaker one at twice that. Its amplitude goes with the
  root of the compressor's power. The blades' tone, about a dozen times higher, is left out: a simplification.
- **Rush**: broad noise by the air's flow and pressure. **Air going back** round the compressor, when the throttle shuts: broad noise
  about 2000 Hz (papers on surge noise in cars put it above 1000 Hz). **Wastegate**: noise by the exhaust that goes round the turbine.
- **Smoothing**: half of the engine's note goes through a low-pass at 350 Hz, for the turbine in the exhaust's way.

What drives each part follows from the physics; the strengths and the noises' pitch are assumed, set by level: in a pull in third from
2000 rpm the whistle is 17 dB(A) under the engine as the boost arrives and 21 at 5700 rpm, faint: an estimate, set by the spectrum
of recordings of road cars with a turbocharger, driven moderately, in which no whistle stands out of the noise. Half a second after
lifting off the air going back is 10 under the engine; the wastegate stays 16 or more under and is hardly heard. No recorded sound is in
the game. A car's file can change each strength (`voice: (turbo: ...)`).

### The ground's sound and marks (`feel.rs`, `audio.rs`, `effects.rs`)

Each wheel in contact is given a ground kind (`Feel`): rubber (asphalt, paint, kerbs,
pavement, concrete), rock, ballast, gravel (also the drawn verges and the training yard),
grass (also the training area's loam strip), earth (scrub, woods, orchards), clay, sand,
wet sand, mud. On a road scene it comes from `surface_near` at the contact point and the
scene's moisture (wet sand, wetland mud); in the places outside the lot's walls
(`training::place_at`) from the piece's look (`Area::piece_at`), between the pieces from
the place's own (`Area::yard_look`: the training yard gravel, the Test Yard asphalt), on
the Scrub Loop from its field's surface under the wheel (`Area::look_at`: the land and
the windrows earth, the track and the berms' faces gravel, the damp loam, the ruts and
the Trial's climb grass, the bowl sand, the bog mud); elsewhere on the lot it is rubber.
The Scrub Loop's ford bed is gravel, the Test Yard's wet pad rubber. The kind is a
look-and-sound class only: the physics keeps its own surface and soil model, and
nothing here feeds back to it. Stone setts are a kind of their own, the eleventh: the
rubber's voices and marks, a bed 5.5 dB(A) over asphalt's at 50 km/h (the target is the
+6 dB(A) a road traffic noise guideline gives uneven sett paving at 50 km/h and above,
as remembered and not checked against its text; an estimate), and a rumble at the rate
the tyre meets the stones, its speed over their 0.10 m pitch: 83 Hz at 30 km/h, 139 Hz
at 50 km/h (derived), noise in a band a quarter of that wide, as strong as the bed before
the ear's weighting (an estimate nobody has judged by ear yet). Per wheel a `Mix` of weights over the eleven kinds follows
the kind with a first-order lag of 60 ms (sum 1, each in 0..1): a wheel crossing a border crossfades, two thirds of the way in 60 ms and 95 % in about 0.2 s. A
contact point that jumps more than 3 m in a frame (a reset, a teleport) starts afresh on
its new ground, and after a silent stretch (paused, muted) the wheel travel is forgotten,
so neither crossfades nor drums from the old place.

**Sound.** All procedural (filtered noise and damped bursts from a seeded LCG), no
recorded material. The ground voice was rebuilt in a sound pass after the owner heard
the first one: hiss in the yard at walking pace and on dry sand, grass like wind, gravel
like glass balls, mud going "glug glug". The causes, measured: layers at 1-9 kHz over an
engine below 500 Hz, so the ground was 5-20 dB(A) over the engine everywhere off the
asphalt; drives that did not fall to zero at walking pace; steady band-passed noise
(read as wind or hiss); resonant filters of Q 8-25 (rings and glides); and levels that
grew only 1-3 dB per doubling of speed against 9-12 dB for real tyres. Every level and
spectrum figure below is an estimate, by kind of source as given; nobody has compared
the voice with recordings of these grounds.

- The rubber voices (scrub, squeal, spin and slide per axle) are those of asphalt,
  scaled per wheel by its rubber share: 1 on rubber, 0.5 on rock, 0 on loose ground. On
  asphalt their output is bit-identical to before the ground voices: a lot drive
  rendered with the old code gave the hash that `lot_drive_raw` checks.
- A ground voice per wheel (four, panned to the wheel's side), on every ground, asphalt
  included, mixes six layers:
  - bed: the rolling noise of a tyre, noise shaped to a broad hump (a low-pass at 2.2
    times the centre, then a band-pass of Q 0.8): no tone, nothing above it. Amplitude
    as speed^1.5 (30 log10 of the speed, silent standing; close-proximity and coast-by
    measurements of car tyres give 25-40 log10). Centres: asphalt 900 Hz (published
    tyre/road spectra peak near 0.8-1.25 kHz), gravel 550 Hz (under its crunch), rock
    700 Hz, ballast 650 Hz, earth 400 Hz, clay 320 Hz, sand 300 Hz, wet sand 260 Hz,
    grass 250 Hz, mud 220 Hz (soft grounds damp the tread's impacts and the air pumping
    that make the upper part), lower by up to a third as the wheel sinks 8 cm.
  - tick: the crunch of stones under the tread, a dense stream of overlapping grains
    (four per wheel, the quietest making way for the next stone, each with its own
    noise), 100 a metre of travel (5-20 mm stones under a tread 100-150 mm wide and
    long, a new row every 10 mm or so, not all heard), the rate jumping to a new value
    between 0.4 and 1.6 of that about 8 times a second (patches), at most 6000 a second.
    Each is a burst of noise dying in 0.4-1 ms (twice that on coarse stone) through its
    own band-pass, Q about 0.7-1.4, anywhere in 350-2000 Hz (log-uniform; 40 % lower on
    coarse stone; 0.75 of that standing, rising to 1.15 at 75 km/h), then a low-pass at
    3.5 kHz: crackle without pitch. Loudness roughly log-normal from stone to stone
    (sigma 1.1, cut at 21 dB over the median, which about one stone in ninety reaches).
    The crunch has a soft limit of its own (at 4, the other layers sharing one at 1.5),
    so its loud stones keep their edge. The first sound pass made these clicks at
    0.9-2.1 kHz, 40 a metre, nearly equal in size, over a smooth bed; the owner heard it
    as synthetic. The band, decay, spread, patches and density now are estimates after
    listening to a recording of a car on gravel (owner's reference, not in the
    repository), checked against coarse figures read off it: its power sits at 0.25-2
    kHz, highest near 0.5-1 kHz, the 4 kHz octave about 13 dB and the 8 kHz one about 22
    dB under the loudest; a dense crackle whose quiet and loud 5 ms stretches differ by
    only 5-8 dB; a loud stone 18 dB over the floor in about one click in seventy; clicks
    falling 10 dB in about 1 ms, centred at 0.4-1.4 kHz, higher at speed. Nothing of the
    recording is used. Measured the same way on the full mix at a steady 60 km/h
    (engine, tyres, ground), the new voice comes close on the high octaves (4 and 8 kHz
    at -11 to -13 and -22 to -24 dB), the loud clicks' centre (0.9-1 kHz), their length
    (0.8-0.85 ms) and the spread of quiet to loud (-6.5 dB); it misses on the loudest
    stones (the top hundredth of clicks 15-17.5 dB over the floor against 18.5-20) and
    its clicks come a little more evenly (interval spread 0.64-0.67 against 0.76-0.86).
  - knock: stones and clods against the floor and arches, 0.15 a metre rolled and 3 a
    metre slid, each 8-20 ms of noise through a band-pass of Q 1.7 at 150-400 Hz.
  - spray: sand and mud thrown by a slipping tyre: low-passed noise below 2.5 times the
    bed's centre (at most 1 kHz), its level wandering between half and one and a half
    (a new random level about 15 times a second, eased over 20 ms), only where the
    sliding speed is more than 15-50 % of the wheel's motion, as the sliding speed^1.5
    up to 20 m/s (mass thrown as the sliding speed, its energy as the square: power as
    the cube), half on firm ground and full sunk 6 cm in.
  - suck: wet ground letting go, 0.8 a metre rolled and 2 a metre slid (at most 12 a
    second), clustered (each makes the next five times likelier for 0.1 s); bursts of
    noise through a band-pass of Q 1.4 at 100-400 Hz, half with a 1 ms attack (slap),
    half 12 ms (suck), dying in 20-80 ms; 0.3 of full on firm ground, full at 6 cm.
  - drum: noise low-passed at 55 Hz (Q 1.7, a gentle peak there), from the wheel's
    vertical travel off the asphalt and the rolling of rock and ballast.

  Stones, clods and sucks grow with the speed they meet the tyre (rolling plus
  sliding): amplitude as the speed, rate as the speed, power as its cube like the bed.
  All layers but the drumming of the wheel's travel grow as the square root of the load
  (3 dB per doubling); that drumming grows with the load directly.
- Levels between grounds, in dB(A) against asphalt at 50 km/h rolling (published
  comparisons of road surfaces and the softness of the ground, ±2 dB): gravel +6,
  ballast +5, rock +4, earth -2, clay -3, mud -3 (more with sinking), grass -6, sand and
  wet sand -6. The bed amplitudes are set from these by measurement (`ground_levels` in
  the sound lab: gravel +5.9, ballast +4.3, rock +3.6, earth -1.6, clay -3.7, grass
  -6.1, sand -6.0, wet sand -6.4; mud misses at -5.3 on firm ground and reaches its
  level only sunk in, where the suck grows).
- Level against the engine: the ground voices' master level puts the asphalt bed about 3
  dB(A) under il Camoscio's engine voice at a steady 50 km/h (period road tests of
  small cars find tyre and engine noise about level at 50-60 km/h). A mix choice: there
  is no runtime cap against the engine; the sound lab's `ground_vs_engine` table checks
  it (5, 30, 50, 60 km/h on asphalt, gravel, grass, dry sand, mud).
- The audio thread reads the layer levels from atomics, smooths them per sample and
  allocates nothing (a test counts allocations while every layer plays). Filter
  coefficients that follow the ground (the bed's and the spray's) are recomputed only
  when the centre moves by 1 %. Rendering one second of all four ground voices with
  every layer on takes 5 to 6 ms on the development machine under load (about 1.5 ms a
  wheel with the gravel crunch's four grains; the voice before the sound pass took
  7.4 ms, 1.86 ms a wheel), 0.5 to 0.9 ms when silent; the tyre voices take 2.4 to
  3.2 ms. Against the tyre voices in the same run: about 2.1 times them, against 2.3
  before the sound pass and 1.6 with its first crunch.
- Measured with il Camoscio holding a steady speed (`ground_vs_engine`; road is
  the tyre and ground voices together, in dB(A) against the engine voice at 5 / 30 / 50
  / 60 km/h): asphalt -17.5 / -7.8 / -2.8 / -2.5 (silent before); gravel -12.4 / -2.5 /
  +3.3 / +3.9 (before +8.8 / +7.0 / +8.4 / +7.7); grass -25.4 / -15.8 / -11.3 / -10.9
  (before +10.1 / +4.5 / +5.5 / +5.0); dry sand -31.5 / -21.7 / -17.9 / -17.4 (before
  +19.5 / +9.5 / +9.2 / +8.7); mud -19.8 / -8.2 / -5.2 / -5.3 (before +17.6 / +8.5 /
  +9.3 / +8.1; the car holds only 29 / 46 / 54 km/h there). Dry sand at a steady speed
  misses its target against asphalt by about 4 dB (quieter): the tyre sinks a few
  centimetres, which lowers the bed, and the A-weighting counts low sound less; its
  spray is heard only when the tyre slips.
- Wet asphalt (the Test Yard's wet pad) sounds as dry asphalt. A wet bed (more hiss of
  spray from the tread at speed) is an option not taken.
- Limits: a replay has no sinkage and no suspension speed, so replayed mud sucks less
  and replayed ruts do not drum. The ground voices do not know the tyre's tread or
  width, nor the car's insulation: every car hears the same ground at the same level.
  The kinds are coarse: a grass verge is gravel where the scene draws a verge.

**Marks.** A mark is a quad strip in world coordinates (`Mark`: two ends, half width,
colour, number of lines, and whether it is a print). Rubber marks are unchanged: black,
unlit (lit under the real sky, see the sky's limits), laid where a tyre slides on rubber.
On loose ground a loaded wheel (over 300 N) leaves a print whether or not it slides: half
width from the tyre's width, wider by up to half with sinkage (6 cm is deep) and by up to
80 % when sliding, colour per kind (dark brown earth, darker flattened grass turning to
earth as it sinks, a pale line in dry sand, dark wet sand, dark mud, three thin lines of
pushed-aside stones on gravel), more opaque with sinkage, a little less when sliding.
Prints are drawn in a second mesh with a lit, alpha-blended material so they take the
scene's light like the ground under them; rubber marks keep their own mesh, unlit under
the painted sky. Rock and ballast leave only faint scuffs when sliding. A print grows
while the wheel goes straight on the same kind (up to 3 m a piece, within 1.8 degrees of
the piece's first step so a bend is not cut, and within 4 mm of the ground at a quarter,
half and three quarters of its length), so long tracks cost few pieces. Points lie on the
drawn ground: the physics' level height under the contact (`height_near`) goes through
the scene's drawn-ground lowering (which on the roads follows the
ground drawn up to a few cm lower beside the road); in the training area it is the area's
own height. Rubber and prints share the graphics preset's budget of quads (800 / 2000 /
3000), oldest first: a gravel print is three quads, any other piece one. A piece is 80
bytes in memory, at most 240 KB at the high budget. Rebuilding both meshes with 3000
quads takes 0.24 to 0.36 ms; laying marks takes under a microsecond per frame. The marks
are look-only: the physics' own rut memory is separate and does not see them.

### The training area (`training.rs`, `training_view.rs`)

West of the lot, through a 12 m gate in the middle of its west wall, an off-road
training area of about 175 × 300 m: every ground and slope the cars meet off the road,
side by side, as plain pieces on a gravel yard (the player's side is in the
[guide](manual.md#the-training-area)).

- **One surface for the tyres and the eye.** Every piece is a lattice of node heights
  over a rectangle, planar over the two triangles of each cell (split along the diagonal
  from node (i, k) to (i + 1, k + 1), as the scenes' terrain mesh). `Piece::height`
  finds the cell by binary search and interpolates on its triangle; `training_view`
  draws those same triangles, so the drawn ground is never above or below what the
  wheels roll on. Profiles that are products of a profile along a lane and one across it
  (ramps, side slopes, ruts, steps, crests) need only their break points; the twister is
  sampled on a 0.2 × 0.175 m lattice (its surface is the lattice's triangles, not the
  sine it is sampled from). The ditch is a turned piece (its own axes at 45° to the
  world's), so its sides are straight. A piece's outer nodes are at 0, so it meets the
  yard without a step; a "vertical" face (a step, a ramp's side) is a slope over 2 cm,
  as the lot's kerbs. Pieces do not overlap, and a 4 m grid over the area lists the
  pieces in each cell.
- **The lot is untouched.** `Layout::terrain` returns `LotTerrain`: a query outside the
  area's rectangle (x from −275 to −100.6, |z| ≤ 150) goes straight to the lot's own
  `Composite` and returns what it returned before; `flat_region` of a rectangle reaching
  into the area is the lot's answer only if no piece with height meets it. The wall's
  south part past the gate is appended at the end of the obstacle list, so every other
  obstacle keeps its index. Checked by `the_lot_is_unchanged` (heights, grounds and flat
  regions bit for bit at about 240 000 points) and by the self-test's output, identical to
  before.
- **Grounds.** The soil strips and ramps are the scenes' soils (`SoilKind`: Wong's Table
  2.3 values, see "Loose ground"): grass on sandy loam, wet sand (the LETE sand), dry
  sand, clayey soil, mud; the mud pit is the mud as a layer 15 cm deep over firm ground
  (`Soil::with_depth`, the depth the soil tests use for mud on firm ground), the deep mud
  has no bottom; the ruts are in the wet sandy loam. Asphalt is the tyre's reference
  surface (1.0), the gravel strip loose gravel and the yard packed gravel
  (see "Loose ground"). Every other piece is concrete, ASSUMED as grippy as dry asphalt (1.0):
  no measured figure for brushed concrete is used.
- **Geometry** (choices, not period data): strips 75 × 15 m; ramps 6 m wide, a 2 m
  easing at half the grade, 10 m at the grade, a 2 m easing, an 8 m top, down the far
  side at the grade or 20 %, whichever is gentler (heights 1.2 m at 10 % to 6 m at 50 %);
  side slopes 8 m across at 15 and 25 %, twisting in over 10 m; twister humps and holes
  of 20 cm, 2.4 m apart along and 1.4 m across (within the cars' wheelbases of
  1.84-2.45 m and at their widest track, so diagonal wheels stand on humps); ruts 20 cm
  deep, 1.44 m apart; steps of 15 and 25 cm; a ditch 0.5 m deep, 1 m wide at the bottom
  and 3 m at the top, at 45° to its lane; crests of 20 and 40 % over 3 m each side, sharp
  on top.
- **Start points.** `--at offroad` (outside the gate) and `--at KEY` for each piece put
  the car 4 m before it, facing in. A reset in the area (`teleport_level`) lifts the car
  by the highest ground in a square of 2.6 m half side round it (sampled every 5 cm, and
  every piece node in it, so the twister's humps are not missed), so no wheel starts
  under a slope; inside the
  lot nothing changed.
- **Drawn.** The yard is the area less the pieces' rectangles (a grid with lines on all
  their edges, `ground_look`), with the triangles between a turned piece's outline and
  its bounding box; faces steeper than 60° in a darker colour; labels painted on the yard
  before each lane in the road signs' 5 × 7 pixel font (`scenery_view::glyph`, with a
  % sign added). The lot's outer grass is not drawn under the area (the holes go below
  it), its trees are moved out of it. Labels and the sign before the gate are paint 4 mm
  over the ground, as the lot's markings. The area is two meshes: the flat ground
  (yard and strips, indexed, about 220 000 triangles) and the rest (pieces cut fine,
  stones, labels, about 99 000; `area_mesh_size`, `ground_mesh_sizes`).
- **Cost.** The lot pays one rectangle test per query. In the area a tick of the 4x4
  (`step_cost_in_the_area`, wall time, this machine, one run) cost about the same on the
  yard as on the lot's asphalt (57 against 62 µs), 76 µs on the dry sand and 97 µs on
  the twister (the enveloping contact on uneven ground), well inside the 1 ms tick. Offscreen at
  1600x900 on `high` (`--shots`, which then went by the clock, 3000 frames a view, this machine shared with other
  builds): about 250-300 fps looking over the area from above or driving in it, the same
  as over the lot (about 260); single readings down to 115-180 fps came while the
  machine was busy, in the lot's views too.
- **What the cars do there** is printed, not asserted:
  `cars_on_the_20_percent_ramp_and_the_dry_sand` (each car up the 20 % ramp, stopped and
  held mid-slope, restarted; from rest on the dry sand; over the twister at 1.5 m/s) and
  the slow `course_table` (every car through every piece). Their results are in the
  guide.
- **Limits.** No signs or fences to hit: the labels are paint, the yard ends in grass
  that drives as the lot's grass always did (rigid, the reference friction). The soil
  ramps' sides are walls, as if the sand were held in a concrete trough. The soils keep
  no memory between passes (the car carries its ruts, the ground does not), so the ruts
  are geometry. The ground is dry; wet versions of the strips are not offered.

### The Scrub Loop and the Test Yard (`circuit.rs`, `test_yard.rs`, `courses.rs`, `challenges.rs`)

Two more places outside the lot: the Test Yard built with the training area's pieces,
the Scrub Loop on a height field of its own (the player's side is in the guide:
[the Scrub Loop](manual.md#the-scrub-loop), [the Test Yard](manual.md#the-test-yard), [timed runs](manual.md#timed-runs)).

- **Where each is described** (`challenges.rs`). Each is one entry of the table of timed
  places, as each car is one folder: its `Place` (the key the best times
  are saved under: `circuit`, `yard`; the races on the roads have no entry here, each is
  its file, `races.rs`) and its `PlaceDef` in its own module
  (`circuit::PLACE`, `test_yard::PLACE`): its name, its cards' and readout's words, and
  its `Challenge` on the lot's ground: its area, its course (which carries its cones), its `--at` points and where its START board
  stands, read from its file (`challenges::lot_course`, `challenges::lot_board`). One challenge per ground: the run goes to the first course whose bounds hold
  the car.
  `Place::lot()` walks the two in the table's order, which is the order of the lot's
  courses, of their cones in the lot's list and of their areas in `LotTerrain`. The run,
  the HUD, the cards, the cones' fading and the start markers read the entry and the
  course it builds; the lot's ground plan (the drawing, the obstacle list, the cones'
  place bounds) names the two modules. Adding one: `AGENTS.md`, "Adding a challenge".

- **Where.** The Scrub Loop (`--at circuit`) east of the lot (x 100.6 to 520, z −165 to
  150) through a 12 m gate in the east wall (z −14 to −2, clear of the self-test's run
  into the wall at z 4); the Test Yard (`--at yard`) south of it (x −60 to 100.6, z 60.6
  to 245) through a 7.5 m gate at the east end of the south wall (x 91.5 to 99, where the
  lot's loop lane passes the bay rows' ends). The two meet on the line x 100.6 (the east
  wall's outer face) and share no ground; the yard is asphalt to that line, and its
  slalom runs 6 m west of the gate's middle, so the gates to pass the cones on end 6.35 m
  short of the loop's ground. The wall pieces past the gates are appended at the end of
  the obstacle list, the circuit's start/finish posts, the yard's two parked cars and
  both places' cones after the lot's own, so every existing index is kept. `LotTerrain`
  holds a list of areas (`training::Area`, now with its own bounds and plain ground, or
  the Scrub Loop's height field, `Area::with_field`): a query goes to the area holding
  the point, else to the lot exactly as before.
- **The Scrub Loop's ground** (`circuit.rs`, `field.rs`). One height field over the
  whole place (`field::Field`): a lattice of 4 m blocks (`BLOCK`), each cut into n × n
  cells (1 on the open land, 4 along a way and its windrows, so 1 m cells; 8 at the ford
  and the whoops, 0.5 m; 16 at the ruts, 0.25 m), every cell two triangles split along
  the same diagonal, as the training area's pieces are. Where a finer block meets a
  coarser one, the finer block's nodes on the shared edge are set on the coarser edge's
  line, so the surface has no step and the mesh no crack. The field's triangles are both
  the ground the physics rolls on and the ground drawn, so the drawn ground is the driven
  ground by construction (`the_drawn_ground_is_never_above_the_physics_ground`, for the
  Test Yard's asphalt too; the view only cuts a triangle into smaller ones in its own
  plane, for its colours). Why: the lap before was a turtle path of straight frames and
  arcs on flat land at the lot's level, each frame a piece of its own meeting the land
  at 0; rolling land under and between the ways cannot be built that way without seams,
  and a field is one surface. Each cell carries a surface (`Surface`: its look, its
  `Ground`, and the way it belongs to, if any: the lap's `"A"`, the Trial's `"trial"`, or
  none for the land, the verges and the windrows). The ground has no step
  (`ground_is_continuous`: between points 5 mm apart, along and across every way and over
  the land, at most 1 cm), meets the lot's level at the bounds and in the gate
  (`the_edges_meet_the_lot`).
- **The ways** are smooth curves: a uniform cubic B-spline through hand-set points (x, z,
  height, half width; `LAP`, 59 points, closed; `TRIAL`, 10, its ends set on the lap's
  own line, `TRIAL_ENDS`), resampled every 0.5 m (`STEP`), the curvature smoothed over 8 m
  either way; a third way, straight and with the gate's own ruled edges, runs from the
  wall's gate to the home straight's edge. The curve passes near its points, not through
  them, so no bend has a corner and no grade a kink. Every figure of the points is a
  course-design choice. Measured on the lap's centre line (`the_lap_measures`): 1432.5 m;
  heights −0.95 to 12.46 m; steepest 9.6 % (at 716 m, the climb); tightest bend 15.1 m
  in radius (at 568 m, the hairpin; smoothed over 16 m); the nearest two legs 33.2 m
  apart across the land (at 544 and 606 m); the Trial 143.3 m, up to 23.9 % up and 18.0 %
  down.
- **How the height is made** (`Geo::height`). Each point of the place is placed by the
  nearest point of each way within 16 m (`SEARCH`): how far along, how far across, how far
  beyond the edge. On the track the height is the way's own there, leaning into the bend
  by its curvature times 1.6 (`BANK_GAIN`), at most 5 % (`BANK_MAX`), except on the
  off-camber stretch of the drop (8 % the other way, `SIDEHILL`, 48 m), with the stretch's
  own shape on it: the ford's dip (`FORD_D` 15 cm over 14 m), the whoops (`WHOOP_H` 13 cm
  from trough to crest, `WHOOP_PITCH` 6 m, over 48 m, a sine set off a quarter of a
  roller from edge to edge), the ruts (`LOOP_RUT_D` 5 cm, the training area's track and
  bottoms, `RUT_WALL` 0.25 m walls, over 30 m). Past the edge the track's height carries
  on across a verge (`ROW_VERGE` 1 m, ±0.35 m along) and under a windrow (a smooth hump,
  16 t² (1 − t)² across its base), and from the windrow's inner foot over its base and
  4 m more (`BLEND`) the ground goes over to the land's height, so the track runs in
  shallow cuts and on low fills. Where two ways come near (the Trial's ends, the gate)
  their heights are weighted by how near each is, and a windrow stands on neither's
  track. Each way's edges, verges and windrows wander along it (`EDGE_VARY` 0.3 m;
  choices, for the look), so no edge is ruled.
- **The land** (`Geo::land`): the ways' own heights every 6 m spread by inverse
  distance, so the land follows the ways (a hill under the climb, a hollow by the ford),
  with two layers of swells on top (0.7 m either way over 38 m and 0.22 m over 13 m,
  `SWELLS`), the spectators' bank (a ridge 1.8 m high and 16 m across at its foot east of
  the home straight, `BANK_RIDGE`, `BANK_H`), falling to the lot's level (0) over the last
  35 m inside the bounds (`EDGE_FADE`). Its dry ground gives way to the grass outside
  between 10 and 46 m inside the bounds, wandering, over 9 m (`OUTLINE`, `outside`): the
  place has no straight edge. All choices.
- **The grounds** (`surfaces`). The track (the lap's, the Trial's and the berms' faces):
  rigid, packed gravel (`PACKED_GRAVEL_MU`, see "Loose ground"), as the
  training area's yard. The land and the verges: loose gravel and soil over a firm bed
  (`infield`: the sandy loam 3 cm deep, ASSUMED, `INFIELD_DEPTH`, under the scrub's grip;
  read off a photo of such a track; the physics has no tabled
  gravel soil, so the loam stands in). The windrows: loose sandy loam 10 cm deep under
  grass grip (`ROW_DEPTH`, ESTIMATE: graded spoil, not compacted). The ford's bed: the
  track's rigid gravel, drawn wet (ASSUMED: wet gravel as dry, no figure found). Thin
  soft layers over a firm bed on the lap (choices): 3 cm of the wet loam for 22 m out of
  the ford, 4 cm of dry sand round the bowl (72 m), the ruts' 5 cm of wet loam. On the
  Trial: the training mud pit's mud, 15 cm over firm (`MUD_PIT_DEPTH`) in the bog (12 m),
  and 10 cm of sandy loam over firm (`LOAM_DEPTH`) on the climb (22 m).
- **Windrows and berms** (`Way::new`, `Geo::row`). Both edges of every way carry a
  windrow, the low bank of loose dirt a grader leaves beside a dirt track: `ROW_H`
  0.30 m high on a `ROW_W` 2.5 m base, the height varying along the way by 30 %
  (`ROW_VARY`, for the look), its foot a verge out from the edge. ESTIMATE: club
  motocross and grass-track practice puts them a few tens of centimetres high and 1 to
  2 m wide; 0.40 m on 2.5 m was the size the lap before settled on (the owner accepted
  it), lowered here by test (below). On the outside of a bend tighter than 45 m in radius
  (`BERM_R`) the windrow grows into a berm, full from 24 m: 0.6 m high on a 6 m base, its
  foot 0.2 m from the edge (`BERM_H`, `BERM_W`, `BERM_VERGE`; ESTIMATE of a worn
  motocross berm), its face (where it is more than half a berm) packed gravel, rigid,
  and part of the way. The windrows fade out within 6 m of the bounds (`ROW_FADE`) and
  have no gaps: the owner's call on the lap before (R brings a car back).
- **Stations** (`Circuit::new`). Eleven lines across the lap, each from 1 m past its left
  edge to 1 m past its right, at (measured along the lap, `the_lap_measures`): start 0,
  ford 148.0 m, esses 217.5, bowl 397.5, whoops 469.5, hairpin 575.0, climb 684.5,
  hilltop 849.0, ruts 957.0, knoll 1099.5, last turn 1273.0; their start points (`--at
  circuit-KEY`) 12 to 40 m before the line on the centre line, facing along (the start's
  15 m). No station has an end line, a lane or a gate of cones: a station is one line,
  with the wide line's `NEAR` 3.5 m at either end. Marked by a pair of small orange flags
  on thin posts beside its ends, drawn only. The only line painted across the track is
  the start/finish line, under a chequered banner on two steel posts (`POST_R` 0.15 m,
  solid).
- **The Trial** (`TRIAL`; choices). The one harder way: it leaves the lap before the
  carousel, goes straight on where the lap bends round the knoll, and rejoins it before
  the last turn: 143 m against the carousel's 230 m, 4.8 m wide. A bog of 12 m, a firm,
  level landing of 8 m (the Trial's points rise all the way from the fork, so there is
  no hollow at the climb's foot), the climb straight up the knoll's east face to its top
  8.6 m up, and down the far side. The knoll's station line runs on across the Trial at
  the knoll's top (`Station::alt`, with the same reach), so a lap by the Trial misses no
  station (`a_lap_by_the_trial_misses_nothing`, `the_knolls_lines_are_pinned`). The rule:
  it is quicker than the carousel for no car at the careful pace (asserted by
  `the_trial_beside_the_carousel`).
- **Choices made by test** (each measured on the game's own runs at the careful pace):
  - the ruts' depth, 5 cm: at 8 cm la Scheggia, la Paciosa and la Peperina scraped
    their floors; at 5 cm no car's floor touches;
  - the whoops' height, 13 cm: at 16 cm la Paciosa's floor touched;
  - the berm, 0.6 m on 6 m: la Scheggia beached on a berm of 0.9 m on 4 m;
  - the windrows' height, 0.30 m: at 0.40 m la Scheggia stuck running off over one at
    8 m/s, turned 20 and 45° off the way; la Peperina on slicks could not climb
    back over one from the land in any way tried; and the 4x4 with the lever out and
    la Peperina on road tyres stayed beached astride the crest
    (`windrows_are_crossed_and_climbed`, `a_car_left_on_a_windrow_gets_off`);
  - the carousel's way in eased and widened (half width 4.2 m at its narrowest point,
    `LAP`): the minibus ran wide of a tighter one;
  - the Trial's landing: with the bog running to the climb's foot, R from a car stopped
    on the climb went back 50.4 m, to before the bog; with the bog ending 8 m before the
    climb, at most 12.5 m.
- **What the cars do** (`loop_tests.rs`; a scripted driver, not a car's best). The
  careful driver (`CAREFUL`, choices: 12 m/s at most, 3 m/s² across a bend of the radius
  measured on the lap's line, slowing at 1.5 m/s², 5 m/s through the ford and the ruts, 6
  over the whoops, 7 on the bowl's sand) holds its speed feathering the throttle against
  wheelspin (`drive`: no more throttle once the fastest rim runs 10 % plus 0.5 m/s ahead
  of the car, a choice; at the training tests' 25 % the minibus's inner rear wheel spun her tail
  wide round the carousel). Every car's lap
  (`a_fair_lap_for_every_car`, all of it asserted): no station missed, no penalty,
  never off the way, the floor never touching (la Zeppa's front apron brushes the ground once), never all four wheels off the ground;
  the most off the line
  1.0 to 1.7 m:

  | Car | Careful lap | The Trial | The carousel |
  | --- | --- | --- | --- |
  | il Camoscio, lever in | 2:28.5 | 28.8 s (+8.9 s) | 19.9 s |
  | il Camoscio, lever out | 2:30.4 | 30.8 s (+10.9 s) | 19.9 s |
  | la Scheggia | 2:29.5 | stuck in the bog | 19.8 s |
  | la Piera | 2:37.4 | stops on the climb | 20.6 s |
  | la Peperina, slicks | 2:27.0 | 30.8 s (+11.0 s) | 19.8 s |
  | la Peperina, road tyres | 2:25.9 | 28.1 s (+8.3 s) | 19.8 s |
  | la Paciosa | 2:27.4 | 28.4 s (+8.5 s) | 19.9 s |
  | la Berta | 2:29.5 | 29.3 s (+9.3 s) | 20.0 s |
  | la Gipippa, lever in | 2:25.9 | 28.0 s (+8.1 s) | 19.9 s |
  | la Gipippa, lever out | 2:26.7 | 28.2 s (+8.3 s) | 19.9 s |
  | la Lepre | 2:27.1 | 28.0 s (+8.1 s) | 19.9 s |
  | la Scatoletta | 2:29.0 | 28.7 s (+8.8 s) | 19.9 s |
  | la Zeppa | 2:25.8 | 27.8 s (+7.9 s) | 19.9 s |
  | la Codamozza | 2:27.7 | 28.3 s (+8.4 s) | 19.9 s |
  | il Soffione | 2:25.7 | 27.8 s (+7.9 s) | 19.8 s |
  | la Visiera | 2:25.2 | 27.7 s (+7.9 s) | 19.8 s |
  | la Tozza | 2:26.1 | 27.6 s (+7.8 s) | 19.9 s |
  | la Briciola | 2:27.6 | 28.6 s (+8.7 s) | 19.9 s |
  | la Cassapanca | 2:26.6 | 27.5 s (+7.6 s) | 20.0 s |
  | la Grintosa | 2:25.6 | 26.9 s (+7.1 s) | 19.9 s |

  The Trial's driver (`TRIAL_PACE`, choices) asks 6 m/s into the bog and up the climb and
  4 down; the Trial's and the carousel's times run from the fork to the join. Over the
  Trial every car that gets through but la Gipippa touches her floor (la Peperina
  for 2.5 s on slicks and 1.4 s on road tyres, la Visiera for 1.8 s, il Soffione and la Tozza for 1.4 s, la Paciosa for 1.1 s, la Zeppa for 0.7 s, the others for at most 0.26 s). Too fast into the bowl
  (`the_bowls_berm_gives_a_car_back`, the careful lap with the sand asked at 10, 12 and
  14 m/s): at 10 m/s no car goes more than 1.8 m off its line; at 12 they hold the bend within 3.9 m; at 14 m/s
  they slide 4.9 to 6.4 m wide onto the berm, off the way for up to 1.0 s, and
  come back; la Piera, who goes no faster than some 13 m/s there, stays within 3.6 m. None is left on it.
- **Windrows driven** (`course_tests.rs`, all eight rows, beside the first straight of
  the lap that is lined both sides, level within 3 %, clear of the ford, the whoops and
  the ruts and with open land beside it: at 629 m, the windrow 0.33 m there; the place
  is pinned in the test, so a move of it is reported). Running off
  at 8 m/s turned 20 and 45° off the way, every car gets across in 2.5 to 4.8 s.
  Back from the land from rest, about 25 m from the windrow's foot, square on and at
  45°, on 0.15 to full throttle (`windrows_are_crossed_and_climbed`): every car gets
  back both ways on a quarter of throttle or more (0.15 is too little for la Piera, la Peperina
  and la Grintosa at 45°). Low cars scrape (la Paciosa with 61 kN on her
  floor square on). Left astride a windrow's crest, the floor on it
  (`a_car_left_on_a_windrow_gets_off`, `BEACHED_ASTRIDE`): most cars get off in 2.5 to 4.4 s,
  la Berta in 11 s, la Gipippa with the lever out, il Soffione and la Tozza in 28 s, la Briciola in 33 s; la Peperina on
  slicks, la Paciosa, la Zeppa, la Visiera and la Cassapanca stay beached. The windrows'
  crests as the field has them stand at 71 to 100 % of their height, by where its 1 m
  cells' nodes fall across the 2.5 m base: with `ROW_VARY`, about 0.15 to 0.39 m. No
  careful lap leaves a car on one; R brings it back.
- **Cuts** (`cutting_across_the_land`). Every pair of the lap's legs that come within
  80 m of each other across the land (more than 100 m apart along it), each way round:
  the 4x4 with the lever in on the way at the careful pace and straight across the land
  at 6, 9, 12 and 15 m/s where no station lies on the stretch cut off, at 6 and 12 m/s
  where one does. Every cut lap either takes no less time than the lap on the way, with
  its penalties, or misses a station whole and has no time; the rest stuck on the land. No cut pays.
- **What is solid** (`Circuit::solids`, appended to the lot's obstacles after every
  earlier one, so their indices are kept). The start/finish posts, every tree's and
  pine's trunk (a circle of 0.03 of its height plus 8 cm) and every rock (a circle of
  0.4 of its width), the spectators' rail and the marshals' hut (boxes). Bushes are soft
  (drawn only). The props stand on a 7 m lattice, moved about in their cells, thicker in
  patches and in a loose belt along the land's outline, none on the bank and none nearer
  a way than 3 m (a bush), 5 m (a rock) or 8 m (a tree) beyond a windrow's outer foot
  (choices).
- **The ford's water** is drawn only (`circuit_view::water`: a level sheet 15 cm over the
  lowest of the ford's bed, cut at the water's edge on the ground's own triangles). The
  tyres run on the bed. NOT MODELLED: water (no drag, buoyancy, wading depth, wave or
  spray in the physics), so the ford drives as a dip.
- **Reset on the places** (`courses.rs` `Course::safe_spot`, `firm_and_level`,
  `course_run.rs`). R on the Scrub Loop or in the Test Yard (the input asks the timed
  run when the car is on one of them; elsewhere R is the reset where the car is, as
  before) teleports the car, stopped and facing the way round, to the nearest spot of the
  place's way: a point every metre of the lap's and the Trial's centre lines, or of
  straight lines through the yard's challenges' start points to the bay. A spot
  qualifies when the whole car's footprint (±2.6 m along and ±1.2 m across, `LEVEL_HALF`,
  every half metre) is firm (no soil layer deeper than 6 cm, `FIRM_DEPTH`: the loop's
  thin layers, 3 to 5 cm, are firm, the Trial's 10 cm loam, the bog's mud and the
  windrows' 10 cm are not; the margin keeps every layer clear of the line), level, no
  step over 5 cm between points 5 cm apart within 5 m along (`STEP_RUN`, `STEP_MAX`),
  and at least 3 m from the cones (where they stand now), the posts and, on the
  Scrub Loop, the trees' trunks, the rocks, the rail and the hut (3 m plus their
  radius; a box as the circle round it) and the parked cars (plus 2.3 m); all choices. Level depends on the place
  (`Lie`). In the Test Yard (`Lie::Level`): every point of the footprint within 15 cm of
  the spot's height, and not 5 cm or more below the place's level. On the Scrub Loop
  (`Lie::Rolling`): the steady grade along through the footprint's ends at most 10 %
  (`GRADE_MAX`), every point within 15 cm of that grade's plane, and not in a hollow
  (`hollows`: more than 5 cm below the lower of the highest ground along the way within
  15 m behind and within 15 m ahead, `DIP`, `HOLLOW_RUN`: the ford's bed, a whoop's
  trough), where water would stand. The 10 % is measured: the steepest grade on the
  loop's gravel on which the handbrake holds every car, facing up and facing down, the
  foot off the brake (`the_handbrake_holds_every_car_where_r_puts_it`); facing down the
  weakest is the minibus, holding at 10.8 % and sliding at 11.9 %, then the 4x4 with the
  lever out and la Peperina on road tyres, sliding from about 14.6 % (a rear
  handbrake, its wheels unloaded facing downhill; the period's braking directive asks a
  parking brake to hold the laden car on 18 %, which the model's handbrakes, their
  linkage an estimate, do not all reach on gravel; the 10.8, 11.9 and 14.6 % were
  measured by hand in a sweep on steeper grades that is not kept as a test, the test
  named stands every car on the steepest spots R accepts, 9.6 % up and 9.8 % down). Each spot carries the first step
  whose line is still ahead of it along its way (`tag_route`: an entry line crossed
  brings that step up, a gate's, a stop box's far or a stop line, or a station's line
  across the Trial, puts the next one up); with a run going only spots not past the
  run's step qualify, so R never carries the car past a line it has not crossed, and
  pressing it again never moves it forward. Spots on the car's own way count (the
  way whose edges hold the car, by its own width there and a berm's face with it: the lap
  or the Trial; from the land beyond a windrow the way it was last on, `Runs::was_on`,
  `Course::line_at`, forgotten after any other move). Heights and soils are the
  simulation's own ground's, asked at a point (`Terrain`), and a hollow is worked out when
  the key is pressed. In the Test Yard the nearest such spot wins. On the Scrub
  Loop (rolling ground) it is the first such spot back along the car's way, counted
  along the way from the way's spot nearest the car (round the lap the shorter way
  round), and never more than 0.5 m ahead of that one (`R_AHEAD`, half the spots' 1 m
  spacing; a choice), so within a metre of where the car was: R gives no ground, and
  from the middle of the bog the firm far bank is not taken. There is no other spot to
  fall back on: with none behind it on its own way the car is righted where it stands.
  No cap on the distance back. An open way's two end spots take their hollow mark from
  the spot next to them (they have ground on one side only). Measured with a run going (`r_along_the_lap_and_the_trial`: every 20 m
  round the lap on its line and 2.5 m either side, every 10 m along the Trial, 232
  stops): the car each time back on its way, on its line, at rest; the furthest back
  32.5 m (on the Trial at 110 m, on the steep way down: back to the knoll's top), 13 m
  on the lap (at 160 m, the ford), both held within 2 m by the test; the furthest ahead
  0.5 m, and more than 1 m fails the test. From the land 2 m past a
  windrow's outer foot, every 10 m along both ways and either side
  (`r_from_beyond_a_windrow_is_back_on_the_way`, 292 points): every spot on the way
  left, at most 35.2 m away (more than 37.2 m fails the test) and 1.6 m off the way's line. A car stuck in the bog (la
  Scheggia, la Peperina on slicks) is put back 21 and 23 m, before the bog, on
  firm ground, and makes way again (`a_car_stuck_in_the_bog_gets_out_with_r`). The reset adds 5 s to the penalties (the
  owner's figure) and is not a jump: the run goes on; a teleport is never a line
  crossing (the run's last position is moved with the car).
- **The Test Yard's ground.** Plain asphalt (the tyre's reference surface, 1.0) with two
  pieces: the wet pad and the 12 % ramp (square sides over 2 cm). The wet pad's friction
  scale is wet over dry asphalt from a vehicle-dynamics textbook's table of average
  adhesion coefficients (dry asphalt and concrete peak 0.8-0.9, wet asphalt 0.5-0.7): 0.6
  / 0.85 = 0.706 at the middles, the source band 0.556 to 0.875. Checked by braking
  (`wet_pad_grip_against_its_source`): wet over dry deceleration 0.707 (la Scheggia) and
  0.698 (la Piera). The model scales peak and sliding friction alike and keeps the slip
  stiffness: a limit.
- **The Test Yard's way round** (`TestYard::guide`, drawing only). Built from the challenges'
  own data, so it follows the layout. The line is the car's reference point (the chassis
  frame's origin) through: each entry line's middle; a gate's middle (a gate between two cones
  met square, through points 3 m before and after it along its normal); once round a turn's
  cone starting 5 m inside the check's radius and closing in by a quarter of that over the
  lap, so the way out runs inside the way in (entered and left on tangents); a lemniscate on
  the eight's two cones (its loops reach twice the cones' half spacing out); the stops placed
  for the nose: the longest nose of any car (the largest forward reach of the cars' own
  contact outlines, as the timing finds the nose: la Cassapanca's, 2.30 m ahead of the reference
  point) at the stop box's middle; at the hill start the noses, the longest's to the shortest's
  (la Piera's, 1.42 m), in the middle of the allowed 1.5 m, 0.31 to 1.19 m short of the line; then past
  the parking gap on a lane 9 m out from the bay's middle (clear of the "PARK" paint) to 7 m
  beyond it, and a reverse curve into the bay. A centripetal Catmull-Rom through those points
  (through every one), a node every 0.4 m. `the_guide_does_what_the_challenges_ask` checks it:
  through every entry and gate, once round each turn, the eight's loops round its cones in
  opposite ways, every car's nose inside the stop box and within the hill start's depth at the
  stops, the reverse ending in the bay, at least half the marks' track plus 0.5 m (1.22 m)
  from every cone, and every arrow on the way and along it. Drawn as two faint wheel lines
  1.44 m apart (about the cars' track, an estimate), 0.2 m wide, blended rubber at 13 %
  opacity varying with wear, up to 43 % in the 7 m before each stop, the reverse in 1 m dashes
  at 26 %: one indexed mesh of about 6 500 triangles, 2.6 mm over the asphalt (under the
  paint), no shadow, on every preset. The start box has its "1" painted in it like the other
  numbers. A board on two leaning posts beside the start box, west of it and clear of the
  gate's line (`entrance_board`), shows the yard's plan at 1 : 114 with the same way round
  dashed, small arrowheads where the way is not plain (which way round the wet pad, the full
  turn and each loop of the eight, on past the parking gap; the reverse into it hollow and
  paler), taken from `Guide::arrows`, which come from the shapes the line is built on; the
  challenges' numbers a little to the left of their way and pushed apart where they would
  touch, with a leader line when moved; and a "you are here" dot where the reader stands.
  Faded, with patches where the paint has gone and grime streaks from the top (colours per
  vertex from noise; no image). Scenery only, as the Scrub Loop's flags: the car passes
  through it. All opacities, colours and sizes chosen by eye.
- **Timed runs** (`courses.rs`, `course_run.rs`; each place's words and course from its
  entry in `challenges.rs`). Plain data fed after each physics step:
  the car's centre and nose, heading and speed at sim time, and the place's cones (moved
  over 0.34 m or tipped past 45°: knocked over). Checks are lines crossed in order
  (station lines, cone gates, a challenge's entry line), a turn round a point (angle
  summed within a radius), a figure of eight (each cone's angle counted on its side of
  the middle, 0.7 of a turn each, opposite ways: a loop of 11 m round a cone 8 m from the
  middle spends about 86° on the other side), a stop with the nose in a box or short of a
  line, and the finish in the bay (backed in within 20°, still under 5 cm/s for 1 s).
  Crossing a later check's line first misses the ones between; the hill start's line
  driven over without a stop is missed too (its stop counts only with the nose between
  the painted line's ends, on the ramp). The lap's finish line counts as a later line
  only from the last station on (it is the start line, just crossed). Penalties 2 / 10 /
  3 s are design choices. A shortcut is no time: a station or challenge the car never
  came to before going on (no check of it passed, and its `near` line never crossed: in
  the Test Yard the challenge's entry line, on the Scrub Loop the station's line 3.5 m
  longer at either end, so 4.5 m past the track's edge: a choice that takes in a wide
  line, a berm's outside or a hairpin's exit run wide, and no more, so a car that passes
  further out has driven round the station; the lines of the station the run waits at and
  of every later one are watched, so wide lines past several stations in a row each count
  as come to). Such a lap or run is shown but never a best, and the furthest station
  counts only up to the first one left out. A check missed at a station the car came to,
  by any margin, is the 10 s penalty and the time stands. A run is started, not found:
  each place has a 6 m x 6 m start box (the yard's; the loop's on the home straight's
  track where the gate's way meets it, x 125 to 131, z −8 to −2, centred on the
  `circuit` start point 12 m before the line, clear of the windrows; sizes and place a
  design choice), the run is `Ready` once the car stands in it (under 0.2 m/s), the
  start key opens the name prompt, and the answer arms it: the yard's cones fade in over
  `CONE_FADE_S` (1 s, a design choice; the loop has no cones and waits the same second)
  and only then is the run `Armed`; leaving the box before that voids the start. An armed yard run starts at
  the box's exit, a loop run at the line, so a lap is never timed without a start. The
  coast road's run is started the same way, from a box of the same size off the route:
  on the plain asphalt forecourt in front of the restaurant on the Lampare beach, a point
  measured on the bake (the `start` of `coast.json`: the box, the line, the gate's posts and the
  board), turned to face the start line's
  middle 15.1 m away (so its far side is about 12 m before the line, as the loop's;
  `Course::box_yaw`: the box is tested in its own axes). The line crosses Via Cesare
  Battisti's one-way loop where, turned inland off the forecourt, it runs between two
  houses, and reaches 2 m past the street's verges into their walls: the way out of the
  forecourt is closed by the line from wall to wall, and no car gets round its ends. (The
  loop's two legs are also joined behind the house between them by paved ground: a car
  going up the first leg against its traffic reaches the climb past the line without
  crossing it, and that run is never timed.) The car's home, `--at lampare` and the scene's own start are the box's
  middle. Its START board stands level with the box's far side, 1 m or more beyond its
  side, on the right for the run's way, or on the left where a road, a house or a wall is
  within 1.5 m of it. From the line the run climbs the
  village's streets (the loop, Via Cesare Battisti and Via Stazione, 459 m, at
  most 11 % steep on the bricks baked on 28 December 2026) to the SS113 at Castel di Tusa. Distances along the course count from
  the start line along the race's way, which the game finds over the streets the file names (`race_route.rs`: the
  shortest way over them from line to line, one-way streets as they run, laid smooth). The climb has no splits. The finish is
  off the route too (the file's `finish`): a line across Via Vittorio Emanuele's
  centre line (OpenStreetMap way 1419142552, 45 m from its south end), and the ways in
  from the route (the file's `ways_in`), each a list of streets: the main road (Via Gibilmanna, Viale
  Mazzini, Piazza A. Diaz, Piazza Garibaldi, Via Vittorio Emanuele from the south; 925 m
  from km 23.51) and Via Giovanni Meli (Via Prof. Domenico Portera, Via Giudecca,
  Via Candeloro, Via Veterani, Via Vittorio Emanuele from the north; 2344 m from
  km 22.40, the last 17 m against the street's mapped one-way: no street reaches the line
  from the north the way it runs). The finish line counts crossed either way: its
  `Step::alt` is the same line the other way round, so a one-way course's rule (a line
  counts from the side before it) passes both. The course is measured along the main
  road: 24.46 km. Until 28 December 2026 the file carried the roads' own centre lines; the way found lies on that line within
  0.03 m in the middle of the distances, 0.28 m in 95 of 100 places and 4.7 m at most, at a corner, and is 27 m (0.11 %)
  longer. The clock runs from line to line, and the lines are the same within a fifth of a millimetre, so times stay comparable.
  The ground's roads are asked only near the car, for its lane and its level. Where the car is (`Resolved::locate`) is read from the nearest of the
  route up to the first way in's fork and the ways in; on the main road along it, on another way
  the finish less what is left of that way, so the readout's distance to the finish is
  the way's own. No split lies past the fork, where the first way in leaves the route
  (km 22.40; Contrada San Cosimo, the last, is at km 22.01). The 898 cones stand where the notes of a test drive on the course
  map asked for a side street closed (28 December 2026), in rows made by `tools/cone-rows.py`: along the coast road, in
  the towns and along both ways in, with a gap of 3.3 m where Via Giovanni Meli leaves. At the fork
  before the finish the row ends at the corner of the club block, whose wall closes the rest. On the climb and the coast road
  at least 2.5 m stay free on either side of the run's line, and on the ways in half the widest car's width (a test
  holds both). The towns
  (the file's `towns`) are stretches of the course, each from and to the start, the finish or a
  point: Castel di Tusa from the start to 800 m past the village's
  place, where the houses along the route end (buildings within 200 m of
  the route, per 100 m of it, fall from 10 to 20 to 2 or fewer, measured on the bake of
  21 December 2026), 1.42 km from the start; Cefalù from the fork to the finish. Within
  400 m of the course's centre line in a town (the town's `reach_m`, a choice: the streets of
  both lie within it) the car is never off the route and may take any street; no split
  stands in a town; the cones there show the way and close nothing by rule. Along a way other than the course's own, the town
  reads the course's distance in proportion to the way, so it has no jump where the way
  leaves. What is driven is the course's version (its box, its lines, its cones, the cost of a reset); the towns and the
  streets' numbers are not. The start's
  and the finish's gates stand on posts 120 mm square (`road_course::POST_HALF`, an
  estimate of a light banner gantry's steel posts), their middles 0.3 m beyond the
  asphalt and its verge (a choice: on the pavement just behind the kerb, or
  just past the verge where there is none); where a house stands nearer, the post stands
  against it on the verge, its face 5 cm off the asphalt and off the wall (the start's left post). Before a start
  its readout shows only within 40 m of the box's middle (`SHOW_NEAR`, a choice). A
  cone keeps to its own place's bounds (`layout::place_bounds`: the lot's, the yard's or
  the loop's), so a cone hit in the yard lies where it lands; the yard's challenge cones
  (not the lot's) are out only while a run is armed, running or done, and
  stay down after the finish until the car leaves the place or a run is started again
  (the restart puts them back at once, no fade). The run is fed once a frame, after the
  frame's ticks, and takes its times inside the frame: where the path between two
  observations crosses the line, leaves the box, or (the finish) where the speed falls
  through the threshold, linearly. The run only reads the simulation, apart from two
  writes: the restart key (teleport and cones, as back to the start), and the place's cones,
  stood up again when a run or lap starts, at the frame that sees the start (those within
  5 m of the car left as they lie, and not counted). Its clock is sim time, so pause
  holds it; rewind only draws recorded frames (sim time never goes back) and the run is
  not fed meanwhile. A teleport, a reset in place or a car change ends a run; the reset
  to a safe spot (R on a place, above) does not: with the clock running it is a
  `Penalty::Reset` event like any other penalty (its pop-up, the total clock, the count
  line, `resets` in `best_times.json`). On the coast road R puts the car back on the
  course where a run under way last had it on the course's own streets
  (`road_course::Resolved::on_course`), in the right-hand lane heading along the run
  (`Roads::lane`, the reset's own lane rule): a `Penalty::RoadReset` of
  `ROAD_RESET_S`, 10 s (the owner's choice), the clock going on; split times and the
  record's time include it, and the record keeps the count (`resets`). Out of its place, in
  the lot or on the other place's ground, a run under way lasts 10 s (a choice: off the
  track and back), then ends and a run starts in the place the car is in; a run not under
  way gives way to the other place at once. Best times per place and car in
  `best_times.json` (data folder, through `store`, game runs only): the total, its driving
  time and penalties, the driver's name, the local date of the finish and the furthest
  station; the place's record is the lowest of its cars' rows, computed, not stored. Old
  files load with no name and date, and a row without `resets` with none. Verdicts compare totals at the precision the clock
  shows (tenths), so a tie is not a best. The last name is in `driver.json` (config
  folder), the one driver's name the coast road's records use too (`{"driver": name}`;
  a file this prompt wrote before as `{"name": name}` still loads). What is shown is built by pure modules (`results.rs`, `laps.rs`) and drawn
  in egui (`run_hud.rs`, `name_prompt.rs`) so the text can use dashes and dots the
  Bevy HUD's ASCII font has not.
  The ghost (`ghost.rs`) is the best run's poses, not its inputs, so it is the same on every
  machine and after a change of the physics. 30 frames a second (a choice: at 1 g the
  straight line between two is 1.4 mm off, a t^2 / 8), each the body's place (0.1 mm) and
  turn, each wheel's centre, axle and rolled angle in the body's frame, and the steering.
  The rolled angle is kept whole, not as a turn: at 100 km/h a 0.3 m wheel turns half round
  between two frames, and the shorter way from one to the next would roll it backwards; the
  wheel's own speed says how many turns it made. The file is the frames' differences in
  variable-length numbers, deflated: about 1 KB a second. It is not drawn with suspension
  links. An impact is drawn over one frame (33 ms). The places are built
  once (`Circuit::shared`, `TestYard::shared`, `Area::shared`): a reset in the lot no
  longer builds them to find where the car is (0.15 ms to 0.005 ms a teleport).
- **Cost.** The Test Yard's pieces are one mesh with the training area's, its flat
  ground one indexed mesh with the area's (see "The ground's look"): about 77 000
  triangles on `medium` and `high`. The Scrub Loop's ground is its field's triangles cut
  for their colours (`circuit_view::ground`: the open land's 4 m facets to under 2.9 m,
  a way's own cells to a quarter of their size, verges and windrows as the physics has
  them), what stands on it a mesh of its own (`circuit_view::build`): on `medium` and
  `high` about 264 000 triangles of ground (the physics' field 115 000) and about 31 000
  for the props, the bank's rail and hut, the start/finish gate and the flags
  (`circuit_mesh_size` prints the current figures; the lap before drew 389 000 and
  46 000); on `low` the ground as the physics has it and no bushes. The lot's whole
  world as spawned (every mesh entity once) is about 950 000 triangles on `medium` and
  `high` and 381 921 on `low` (31 December 2026) with the parked cars' real bodies (`lot_scene_triangles`, an upper
  bound on one view's main pass, every mesh once, where the bench counts what one frame
  draws, 379.6 k at its worst; `low`, the budget's preset, is held under its 400 000
  target).
  One frame-rate bench on the loop
  (`7m --bench 30 --car camoscio --at circuit-hilltop`, quality `high`, 3200x1800
  with 4x MSAA, on an M5 Pro, the autodrive wandering near the hilltop):
  296 frames a second on average, the 1 % low 106, the 99th percentile frame 6.4 ms;
  the main pass drew 653 000 triangles on average, 957 000 at most. The lot is rebuilt
  when the quality crosses to or from `low` (`world_key`) on a governor step; the cones
  are drawn again where they are, the car, its marks and a run under way are not
  touched. On `auto` the world waits one frame for the adapter's pick, so a machine that
  gets `low` builds only the light lot. The build takes about 0.66 s for the fine lot
  and 0.18 s for the light one on the development machine: a step up from `low` is a
  hitch of up to about 0.7 s there (longer on the slower machines that step down), a
  step down to `low` about 0.2 s. (Those build times were measured before this lap;
  not measured again.) A tick of the 4x4 with the lever in (`step_cost_on_the_courses`,
  wall time, one thread, with the timed run) on the lot's asphalt and from the loop's
  stations' start points: lot 91.0 µs, ford 100.3, bowl 95.2, whoops 93.1, climb 91.7,
  ruts 93.8, knoll 93.6, the Trial's bog 107.8; on the same machine the lap before cost
  97 to 105 µs at its stations, 164 at its ruts and 97 on the lot (wall times, noisy by
  several µs). The worst case, a car stuck flat out with every wheel spinning, is now
  measured in the Trial's bog (`step_cost_stuck_in_the_mud`); its figure for this lap
  is not recorded here. On the lap before, on the banked hairpin after the mud chicane:
  235 µs a tick on average, 509 µs at most (3.9 ms of physics in a frame of 16.7 ms at
  60 frames a second), on the development machine (an 18-core laptop) at a load average
  of about 9; the hairpin's banks, not the mud, made it dear. Wall times on a shared
  machine: the figure of an unloaded one is nearer the lower end. A tick dearer than
  1 ms would not keep up with real time: a frame runs the ticks its time asks for, at
  most 50 ms of them (`MAX_CATCH_UP`), so the frame rate falls, and past that the game
  runs slower than real time rather than spiralling.
- **Limits and rough points.** No water: the ford is a dip with a sheet drawn over it.
  Past the places' bounds the land is the lot's outer grass (rigid, flat) as before. The
  station flags and the start/finish banner are scenery only (the posts are obstacles).
  A station's line is crossed either way (a car driving the loop backwards is caught by
  the stations it then misses whole). On the loose land a spinning wheel digs in, down to the firm
  bed. Three cars stay beached astride a
  windrow's crest and need R. The shape the field is cut from jumps by up to
  about a centimetre on the inside of the tight bends (the nearest point of a way's 1 m
  polyline; `ground_is_continuous`): the ground itself has no step, a facet lies a
  centimetre off. No test drives the lap on a full throttle as a player might. The
  scripted drivers' paces are choices, and their times are regression
  bands, not what a car can do. The `low` preset's lot draws 381 921 triangles with
  the parked cars' real bodies, 18 079 under its 400 000 target.

### La Paciosa as drawn

`game:` in `assets/cars/paciosa/car.ron` is la Paciosa's game side; its limits:

- She is drawn from her file (`assets/cars/paciosa/paciosa.glb`): a four-door, 4.34 m long,
  1.70 m wide (her one door mirror, on the left, apart) and 1.36 m high, as published. Her
  overhangs, 0.77 and 0.99 m, are an estimate. The model's wheelbase and tracks
  (2.58 m, 1.42 m) are within 2 mm of the physics' (2.579 m, 1.422 m).
- Ground clearance: no figure was found for this car. The physics' lowest point is the
  crossmember under the engine, 144 mm off the road at rest, an estimate from the suspension's
  pivots. The sills are assumed level with it, and the physics' three sill contact points a
  side are there. The drawn sills are 0.20 m off the road, so her sides touch down 55 mm
  before the drawing does.
- The glass of the driven car is the driven cars' one-sided blended glass (`car_view`):
  clear from inside, each pane seen only from outside, so no pane is sorted against
  another. Its tint is the file's material `glass`: a light green, a quarter opaque,
  fainter in the see-through body modes, so the cabin and the far side show through.
- The model sits on the chassis where her file says the chassis' origin is
  (`m7_chassis_origin`), as every car. The physics' loaded wheel centres sit 21 mm lower than
  the model's 0.295 m (the tyres' deflection under the car), so the driven body stands 21 mm
  lower than a parked one.
- The rear axle is drawn as a tube with a differential housing of 105 mm radius (an
  estimate: no dimension was used) between the physics' rear wheel centres, and the
  propeller shaft's rear half as a rod tied to it. The floor is drawn 0.22 m over the model's
  ground and passes under the axle: from outside, the housing's lowest 27 mm show below it, and
  the axle rises inside the body. Three times the rear springs' load at rest (assumed, a round
  figure for a hard bump) puts the axle 92 mm up by the physics' own force laws: 79 mm to where
  the bump rubbers are met and 13 mm on (springs 14.7 kN/m at the lower arms' axle ends; the
  rubbers are in the damper units, which shorten 1.016 mm for each millimetre of wheel travel,
  start at 100 kN/m and stiffen as they are pressed). The housing's top is then 0.50 m up, under
  the back of the cabin, whose faces over it are 0.66 m up. The physics' links
  are drawn as dark rods, as on every car (the front arms and tie bars, the rear axle's
  four links, the rear springs and dampers), except the two front springs: the physics has
  them as rates at the ball joints with pickups 0.9 m up, and rods along them would stand
  through the wings (the file's `m7_springs_hidden`; in no body mode, the frame-only view
  included).
- The contact outline (`contact::CarShape`), measured from her file, has five pieces, the body
  (cut in two at the waist) and four wheel corners. Against walls, rails and other cars that leaves no gap under the
  tail: the body's box spans the whole footprint from the body's lowest point up. The
  gap is against the ground: the rigid axle has no contact point of its own (the same
  as il Camoscio's), and the physics' underbody points are a few on the body, so
  a rock or a kerb's edge between the wheels that would catch the differential housing
  (about 0.17 m off the road) is not felt.
- The cabin, in her file, is an original interior. Estimates, none from a drawing: the
  eyes 1.11 m over the model's ground (a floor 0.20 m up, a seat base 0.16 m over it and the
  eyes 0.75 m over that, as la Peperina's cabin derives them), the wheel's diameter (406 mm),
  the dials' sizes and places. The speedometer's and the rev counter's needles
  follow the sim; the fuel and temperature gauges are fixed (the sim has neither).
  `driver_view_tests` measures where level road first shows from the eyes, straight ahead:
  8.3 m ahead, limited by the bonnet's front edge (the cabin's parts alone would allow 5.9 m).
- Tyre pressures: `paciosa::k_radial` is the only thing in this car's tyre data that
  follows the pressure, and the tunable says so. The spring tunables hold the rates at
  the springs; `front_coilover.rate` and `rear_coilover.rate` are those times the lever
  ratios squared (the rates at the arms' outer ends).
- The engine's voice: the firing frequency follows from six cylinders firing every 120
  degrees; the order weights, edge and hiss are chosen by analogy with the other cars'
  (a smooth six: no half order, no pulse, less edge than the fours). They are assumed:
  no recording was used, and nobody has listened to it yet.
- The two dials' needles are `car_view::DialNeedle`, one mechanism for a speed or an
  engine-speed dial on every car. Its scale (`car_view::DialScale`: the values at the two
  ends and the angles there) is the car's file's: 270 degrees from zero to full scale on
  every dial so far.

### The sky of the real day (`solar.rs`, `sky_clock.rs`, `sky.rs`)

- **The sun's place.** `solar::sun_position` uses NOAA's solar calculator equations (after
  Meeus, *Astronomical Algorithms*, chapter 25 and 28): apparent longitude, obliquity,
  declination and the equation of time, about 0.01 degree, checked against Meeus' example
  25.a. Refraction from Bennett's formula (Meeus 16.4, standard air); a degree below the
  horizon and lower its value there is held, the sun being out of sight. Sunrise and
  sunset are the true centre crossing -0.833 degree (34' refraction, 16' semi-diameter),
  scanned by the minute and bisected. The place is the road scene's map origin
  (`origin_latlon`); the parking lot built in uses the point where the loaded scene bricks have the
  lot stand (`metadata/grounds/`, `about.rs`), and with none read latitude 0, longitude 0.
- **Time.** The computer's clock, read only in `sky_clock::now_unix`, plus the drawer's
  shift; `--time` fixes it. Italian time follows the EU rule (UTC+2 from the last Sunday
  of March to the last Sunday of October, 01:00 UTC), written here, no time-zone crate.
- **Sky and light.** Bevy's atmosphere (Hillaire 2020: transmittance, multiple scattering,
  sky view and aerial perspective tables computed on the GPU; Earth's radius, Rayleigh
  and Mie scattering with 8 km and 1.2 km scale heights). The sun is a directional light
  of 130 000 lux, the light above the air, which the atmosphere dims and colours on its
  way down; the atmosphere's environment light replaces the ambient light and the
  shaded-side fill, and its aerial perspective replaces the distance fog. The clear
  colour is black (space): the atmosphere adds its light over it, and the old horizon
  colour behind it washed the whole sky grey. Tonemapping `TonyMcMapface` (AgX greyed
  the blue).
- **Exposure.** Bevy's auto exposure meters the frame and sets it as a reflected-light
  meter does: the average to an 18 % grey (a flat compensation of -2.47 stops, the
  meter calibration, not a look). At noon on the coast road it lands where a hand-set
  EV100 14 did; at dusk it opens up, as an eye adapts. The camera's base exposure, from
  which the meter corrects, is the sunny-16 rule's EV100 15 (Bevy's default is 9.7), and
  the meter's histogram range moves with it (-13.3 to +2.7 stops instead of -8 to +8), so
  once the meter has settled the lit scene, the sky and the sun look the same: what
  changes is the scale the glow works in (a white wall in full sun within a stop or two
  of 1) and the sun's disc, which overflowed the half-float picture at Bevy's default and
  now fits it (about 48 600 of 65 504 above the air). Unlit materials are not scaled by
  the light, only by the meter, which opens up ten stops or more at dusk: black rubber
  marks came out lighter than the asphalt, so under the real sky the skid marks are drawn
  lit, as the prints and the ground are (`effects.rs`). Lamps stay unlit: la
  Peperina's shift lamps and the tunnel lamps glow at dusk, as lamps do, and at noon read
  as lamps that are on (the shift lamps checked in pictures; the tunnel lamps, on the
  motorway slip road above the route, were not looked at). The meter starts each run
  from no correction and moves 3 stops a second brightening, 1 darkening, so its first
  seconds differ.
- **Two faults of the engine (`engine_fixes.rs`).** Bevy 0.20.1 builds its shaders without
  bounds checks, and two of them wrote outside their buffers. Metal's shader validation
  showed both (28 December 2026, M5 Pro). The light meter adds up a table of 64 places
  with 256 invocations, so every picture wrote past its end: the game puts the missing
  condition into the engine's shader as it starts, and says in the log whether it did or
  whether the shader has changed. A view that no longer draws (the shadow of a light gone
  dark) kept its last list of jobs, which then wrote and read at places that belong to
  others: the game empties the lists after each frame. *Shown:* two hidden runs of this
  code before the cars had lights, on the coast road, with and without the two, 2,400
  pictures each, with two lights of the check's own lit from the 1,200th on and switched
  from the 1,440th, then the view and the cars changed. Without them the meter wrote
  outside 2,398 times, from the first pictures on, lights or none, and the jobs made 153
  writes and 825 reads outside, all after the lights began to switch; with them there was
  none of either. The still picture with a light on is the same (0.01 of 255 steps apart
  on average). The cars' headlamps leave such jobs too, seen in a run of their own; no
  other light of the game was seen to. *Not shown:* that the two caused the freezes of the
  graphics unit in night drives with the car lights. One of those froze after about 6
  minutes; with a trial of the same two fixes one drive of 14 minutes did not, which is a
  sign, not a proof. *When they go:* Bevy has its own fixes on its main branch (pull
  requests 26484 and 26095), in no release yet; a test fails when the engine has them, and
  then these two go.
- **Transparency past its limits (`engine_fixes.rs`).** The lot's far asphalt showed black and white
  dots on `medium` and `high`. They were its oil stains, sealed cracks and tyre marks, whose
  transparency changes across each triangle. With edges smoothed (MSAA) a triangle that covers only
  the edge of a pixel is drawn with its values at the pixel's middle, outside the triangle, and on a
  thin one far away they run past those of its corners. The real sky's picture takes such a
  value as it is; the painted sky's cuts it off. The game puts the limits, 0 and 1, into the
  engine's shader for surfaces as it starts, for every surface that has colours of its own, and
  says in the log whether it did. *Shown* (30 December 2026, M5 Pro, the lot from its start): a
  trial that painted every transparency past the limits pink had it where the dots were; without
  the marks, with one transparency for all of them, without MSAA or under the painted sky there
  was no dot. No mesh of the lot or of the coast at Lampare has a colour or a transparency past 0
  and 1 of its own. The colour runs past them at edges too, and leaves no dot: it is not touched.
- **The sun's glow.** The sun is Bevy's sun disc, half a degree (about 7 px across in a
  1600 px wide view; towards the picture's edges the wide view stretches it, about 1.3 to
  1 sideways 40 degrees off centre, as any flat picture of a 91-degree view does). Round
  it, Bevy's bloom: an energy-conserving glow with no threshold, the eye's and the lens'
  scatter, at 0.1 (an estimate, by looking: 0, 0.05 and 0.1 compared; Bevy's natural
  preset is 0.15). Only light far brighter than its surroundings shows a halo: the sun,
  tens of thousands of times a white wall, and its glints on glass and paint; road lines
  and the car show none, and the picture darkens by about 5 %, the light the glow moves.
  The minimap keeps the painted midday's look under the real sky: its sun
  (`views::FlatSun`), ambient light and exposure are the painted sky's, the sun standing
  where the real one does (at night where the moon does, in midday's colour).
  At Bevy's default base exposure the sun's disc overflowed and the sky was above the
  bloom's firefly filter's knee, which flattened the sun to the sky's level, hence the
  base exposure above. The
  glow is the 3D camera's, drawn before the HUD: text and panels never glow.
- **The HUD over it.** Cameras drawing into one target share their picture only when
  they agree on high dynamic range. Within the pixel cap the 3D camera draws straight into the
  window, so the HUD's and egui's cameras are made HDR with it (`camera::match_overlay_hdr`;
  otherwise each kept a picture of its own, never cleared, over a black scene); with the
  3D view scaled into its own image (a window over the pixel cap) or no sky they stay as
  they were. Blending is
  unchanged: an sRGB target blends in linear light as the HDR one does, and the panels'
  colours over a given scene measure the same as before (a panel over a sky that the real
  sky makes brighter looks lighter, by the same rule). The egui camera has no tone curve
  of its own (it would be one more full-screen pass). Under the telemetry panel, where the
  3D view ends, the old horizon colour is painted: the real sky clears to black and the
  panel's last few percent showed it.
- **Night (`dusk.rs`).** One figure, the sun's true height, lays the night over the day's
  settings, last thing in the frame. Down to -6 degrees (end of civil twilight) nothing
  changes. From there to -9 the sunlight falls by equal shares to four thousandths, where the sky
  it lights is about as bright as the moon's; there the scene's one directional light becomes the
  moon, 0.1 lux, a typical full moon's. Over the same 3 degrees the base exposure goes from EV100
  15 to -0.4, slowly at first, and the meter's range closes on it, so at night the exposure stands
  still: a meter would open the dark until it looked like day. The twilight's own light on the
  ground falls from 3.2 lux at -6 (0.3 foot-candle, National Academies) to the night's 0.02 at -12
  (end of nautical twilight). It is given only as far as the sun's has gone, as the drawn sky
  still lights the scene until then: half a lux at most, a quarter at -9. So no hour of the dusk
  is darker than the night.
  The painted sky goes from midday at sunset to the same night at -12, its flat colours lit
  from sunset on. The exposure is one for the whole
  picture, between the tables' 5 for traffic at night and -3 to -2 for a moonlit land, where a
  real low beam looks as in the picture chosen by eye. The moon's place and the painted night's
  colours are chosen by eye.
- **The cars' lamps (`lamps.rs`).** Where they are, where they point and how they shine comes from
  the car's model file. A lit lamp is its own piece drawn again 2 mm out, glowing. What it lights
  are spot lights: one with shadows for a headlamp in either beam, one without for each red or amber lamp.
  A headlamp's light is a table of candela by angle (`assets/beams/`), looked up for each pixel
  between its angles (`lamp_beam.wesl`). Two tables are measured. One is the median of the headlamps
  of Europe's 20 best-selling cars of 2000 (report UMTRI-2001-19, University of Michigan), 18,900 cd
  dipped and 48,500 cd on main beam. Its cut-off is that median's: softer than one lamp's, as the
  report itself says. The other is the dipped beam of 37 European halogen lamps measured in 1983 to
  1987, their median too (Transportation Research Record 1456, 1994), 13,800 cd; its main beam is
  derived, the other table's by the share of light the two dipped beams have (0.78). La Scheggia and
  la Paciosa have it. The tungsten tables are derived, one from each: the same light by the share
  that the approval rules ask of a tungsten lamp against a halogen one, two thirds on main beam,
  half at the dipped beam's bright spot and up to 0.74 beside it; la Piera and la Berta have the one
  built on the lamps of 2000, il Camoscio and la Gipippa that of the 1980s; the rules do not tell a small lamp from
  a large one. Which lamp a car has rests on little: la Scheggia's halogen on the parts sold for
  such cars, il Camoscio's tungsten on an owners' forum's list of bulbs (weak), la Gipippa's on nothing
  (assumed: her manual says sealed units, not of which kind), la Paciosa's halogen
  on nothing (assumed: both kinds are sold for such saloons). Under 5 degrees down, on the road
  nearer than some 7 m, there is no measurement: the beam goes on falling, all of it at one rate,
  taken from the table's own last measured rows (assumed); left at its lowest figures it painted a
  white patch before the car. The dipped beam does not lean with the car in a bend. One factor is no
  lamp's, an assumption: at night the main beam is drawn 8.6 times stronger, since the picture has
  one exposure where the eye adapts to the dark far road. The tables go into the engine's own light
  shader when the game starts, since the engine's light pictures need a feature the Mac's graphics
  lack; if a newer engine has another shader the game says so and the beam is a plain cone. On Vulkan
  (Linux, and usually Windows) the tables are private variables of the shader, elsewhere constants: written for Vulkan, a
  constant table is copied whole at every look-up, and NVIDIA's compiler was still at it after 45 s
  with nothing drawn meanwhile (RTX 3060, driver 580.196.07, 29 December 2026). Tail,
  stop and turn lamps have strengths inside the rules' limits. Signals flash 90 times a minute (the
  rules allow 60 to 120); the self-cancelling angles, 45 and 15 degrees of the steering wheel, are
  estimates.
- **Frame rate at full screen.** On one night drive on an M5 Pro at `high` (28 December 2026, other
  programs loading the computer) the game drew 30 to 40 pictures a second at full screen on a
  6016x3384 screen with the lamps lit, under the floor of 60. In three spells of a second or less
  with the lamps off it drew 36 to 40, against 31 to 35 just before and after: the lamps, with
  their shadows, take some 3 to 7 ms a picture, and full screen is under the floor at night
  without them too. In a window of 3200x1800 it drew 50 to 55 with the main beam. These are read
  from the drive's log. Measured on its own (29 December 2026, offscreen, il Camoscio standing at
  one place of the coast road, main beam, the median of five rounds, the load not written down):
  15.1 ms a picture at 3200x1800, of which the lamps take 2.9, their shadows being 2.2 of it, the
  moon's shadows 1.4, the air and the sky's light 2.9; and 30.0 ms at 6016x3384, 23.6 with the
  lamps off. So no part left out brings that size to 60, and `high` draws at most 3200x1800 and
  enlarges that under the sharp HUD ("Render scale"); what the enlarging costs on such a screen is
  not measured. At 3200x1800 a night drive holds 60 (the moon's reach, under "The sky of the real
  day"); why the window of 28 December was slower is not known.
- **`low` at night, not measured.** By day `low` draws flat colours with no tone mapping, the
  savings an old computer needs (some 3.5 ms, and 1.5 with debanding, there, "What each part costs
  on integrated graphics"). From sunset on the light and the tone mapping come back (debanding
  stays off), and the lamps with them, so its nights cost more than its days; by how much on such
  a computer is not measured, and there is no lower preset. The change from flat to lit is one
  step, at sunset.
- **What feeds the lamps (`lamp_supply.rs`).** La Piera's lamps follow her engine, by a model of
  her dynamo and its regulator, a tired battery and the wires. The dynamo is joined to the battery
  at every speed. At idle it makes less than the battery holds and takes current from it: the
  lamps are a little under half as bright as at 3,000 rpm, and yellower. From some 1,100 rpm it
  gives. One part is left out by choice: a real car of this kind has a cut-out relay, which joins
  the dynamo at one voltage and parts it once enough current flows back. The light beats in two
  ways. The ignition coil draws its current before each firing through contacts it shares with the
  lamps. And the crank turns faster after each firing and slower in the next compression, by the
  energy of its strokes (the gas by a power law, the inlet's pressure from the load); the dynamo's
  voltage goes with it. A sound battery takes most of that second beat in, and out of gear, where
  the engine works little, it is small. The filaments' heat (0.07 s for a headlamp) lets a part of
  both through, more in the small tail lamps. **The beat's size is set by eye**: her file shows it
  ten times as large as calculated (`look`), since the calculated one is hardly visible. At 900
  rpm out of gear it moves the lit road by 7.7 of the screen's 255 steps, a lit wall by 12 and the
  tail lamps' glass by 43; the calculated size is 1.0, 1.5 and 4.6. Its rhythm and the headlamps'
  mean light stay the calculated ones; the small tail lamps come out a few percent brighter (4 %
  at 900 rpm, calculated). Each picture has the light's mean over its time, so that no beat too
  fast for the pictures shows as a slow one; for the same reason the beat goes back to its
  calculated size between 0.55 and 0.7 firings a picture (from some 2,000 rpm at 60 pictures a
  second, 1,000 at 30). The engine is read and nothing goes back to it. The dynamo's voltage at
  1,100 rpm, its current and its regulator's voltage are a workshop manual's of such cars; the
  speed at which its field dies, the battery, the contacts, the resistances, the field's delay,
  the belt's inertia and the filament's time are estimates
  (`models/cars/piera/build/006-people.py` names each). The other cars say nothing of it: their
  lamps are always the same.
- **Limits.** The moon does not move, and there are no stars, clouds or street lamps. The browser (WebGL2: no
  compute shaders), iOS (no place for the shift in the touch menu yet) and the hole
  detector (`M7_HOLE_CHECK`: its magenta is the clear colour the atmosphere covers) keep
  the painted midday dome, fill light, ambient light and fog. The frame-rate cost of the
  atmosphere and the meter has not been measured on a real graphics card.
- **The ground's shadows.** Under the painted sky the ground (terrain, water) casts no
  shadow and the road casts only on `high` (bridge decks): with a high midday sun a slope
  shades little that a player sees. Under the real sky the December sun stands about 29
  degrees up at noon, 11 at 15:30 and 7 at 16:00 (on the coast road, 17 December), so the terrain, the road and the far field cast on
  `medium` and `high` (`stream::chunk_casts`). Water, lamps, the verge (grass tufts,
  shrubs, posts: small and many) and the masonry faces (2 cm in front of a plain wall face
  that casts the wall's shadow already) still cast none. Measured from the scene's own
  heights along the sun's direction (a scratch test, not kept in the repository: the eye
  1 m above the road centre every 250 m of the route, the ground toward the sun sampled
  from `far_ground` out to 15 km and lowered for the earth's curvature), on 17 December 2026 the sun is hidden at
  15:30 at 9, 16, 20 and 24.7 km along the coast road: by a bank 10-20 m off at km 9,
  16 and 20, by the slope 145 m away at km 24.7 (the owner's note: the car stood in the
  sun on a slope the sun did not reach). The game used to draw all of those in the sun.
  - Distance. The cascades end at the preset's shadow distance (100 m on `medium`,
    650 m on `high`): what stands beyond is drawn sunlit even where the hills hide the
    sun (Bevy has no fade past the last cascade: the shader takes a fragment beyond it as
    lit). What stands within it is shaded by casters at any distance toward the sun: Bevy
    draws the sun's shadow maps with depth clamping, so a caster in front of a cascade's
    near plane lands on that plane, and the far field (the hills out to 32 km) is a
    caster. The probe finds spots shaded only by a ridge 1.5-3.6 km away (km 15-20 at
    08:00 and 16:00-16:15), and renders there show the road in shade with the far field
    casting and in the sun without it. Limit, not measured: the far field is coarse (64 m
    cells, 256 m beyond 5 km), and with the sun 2-5 degrees up a cell a few metres too
    high or low 400-900 m off, near where the loaded chunks end, can shade or light the
    ground by the car wrongly.
  - The reach on `high` (19 December 2026). It was 140 m. The owner's note: at dawn the
    road ahead showed in the sun and then fell into a shadow that should have always been
    there. Measured at their spot, station 2000 of the coast road facing west at 07:45 on
    19 December (the sun about 4 degrees up in the south-east), by offscreen renders at
    1600x900 with only the reach changed (140, 400, 600, 900 m; casters, cascades' count
    and biases as they were). At 140 m the road, the verge and the hillside 150-600 m
    ahead are sunlit. At 400 m and more that ground is in the hill's shade, and it stays
    in shade as the car comes near. The probe below (ground toward the sun, from the
    scene's heights) puts that stretch in the shade too. So the cause was the reach alone,
    not missing casters: the hill that shades it already cast within 140 m. The reach is
    now 650 m, the trees' draw range (`trees` under `reach` in `assets/quality.json`): no tree,
    and no road nearer than the last tree, is drawn sunlit in a hill's shade (test
    `quality::tests::high_shadows_reach_as_far_as_the_trees`). Under the painted sky (web,
    iPad: a high sun, the ground not casting, one cascade on the web, where 650 m would
    blur the car's own shadow to 78 cm a texel) `high` keeps 140 m on 2048 texels
    (`quality::Preset::shadow_under`). The map grew from 2048 to
    4096 texels a side so that the nearer cascades stay as sharp: Bevy spaces three
    cascades geometrically, ending at 14, 95 and 650 m, and a texel is the cascade's
    bounding diameter over the map's size. At the chase camera's 62 degrees (16:9) that
    is 0.85, 5.7 and 39 cm, where it was 1.7, 5.3 and 16.8 cm (cascades ending at 14, 44
    and 140 m): up to 14 m twice as sharp, 14-44 m 8 percent coarser, 44-95 m three times
    sharper, 95-140 m 2.3 times coarser. Depth memory: 3 x 4096^2 x 4
    bytes = 201 MB, where it was 50 MB. Renders at 09:30 and 15:00 at four places
    (Castel di Tusa, Finale, km 9 and 21) show the near and middle shadows unchanged.
    The same stretch on busa at 08:30 (stations 5000-7000 facing west) shows the same
    fault before and its fix after. Cost, offscreen at 1600x900 on an M5 Max, 3000 frames
    on autodrive out of Castel di Tusa at 07:45, a 3300-frame run's wall time less a
    300-frame run's, old and new alternated, load average 6-17 from other sessions: 109.6
    fps (9.12 ms) before and 97.9 fps (10.21 ms) after, the mean of two rounds each (a
    third old run was spoiled by a load spike and dropped). That is +1.1 ms a frame.
    Shadow-pass draws, from the sun's `CascadesVisibleEntities` in the same runs (mean of
    3100 frames): the road view's three cascades 240 (61, 75, 104) before and 344 (61,
    92, 192) after. The other cameras' cascades (the minimap's, on only 20 times a second,
    and the 2D cameras' of the HUD, which Bevy also builds and culls cascades for and
    which draw no shadows) listed about 1200 entities in both; since then those views have
    no cascades (`quality::shadow_views_3d_only`, the minimap's render layer). The same
    measurement on the code with that change (main 51fcd56), three alternated rounds at
    load average 3-5: 8.0 ms a frame (124 fps median) with 140 m on 2048 texels, 9.1 ms
    (110 fps) with 650 m on 4096; shadow draws of the road view 243 and 355, of every
    other view 0. The longer reach costs about 1.1 ms a frame in both. Tried and not taken, in runs of the same
    kind: four cascades of 2048 texels to 400 m, about 98 fps, the cost of the three of
    4096 to 650 m for a reach of 400 m only (texels 1.7, 5.1, 15.7 and 48 cm).
  - The moon's reach (29 December 2026). At night `high` shades to 140 m (`moon_reach` in
    `assets/quality.json`), on the same maps of 4096 texels, from the frame in which the moon
    takes the sun's place. It loses the shadows of what stands further off, the trees on the
    hills above all: on the coast road under a wooded hill 0.3 % of the picture's pixels change by
    more than 4 steps of 255 and 0.02 % by more than 8; in a bay, in a town street and near Cefalù
    0.1 % or less by more than 4 (3200x1800, lamps on high beam and off). At the moment of the
    change, the sun 9 degrees down, no pixel differs by more than a step on the coast road, and a few
    dozen do in the bay and the street. A recorded 33 s drive on the coast road at 3200x1800, il
    Camoscio on the high beam, offscreen on an M5 Pro at a load average of 5 to 6: 14.1 ms a picture
    before, the slowest tenth from 16.2 ms, and 12.9 and 14.8 ms after. Maps of 2048 as well: 12.7
    and 14.5 ms; not taken, for the headlamps' shadow maps have the same size.
  - Rejected: a horizon test (one sample of the terrain toward the sun, dimming the sun
    when it is hidden). Bevy's atmosphere takes the sky's light from the same light's
    colour and strength, so the sky would go dark with it, and one sample for the whole
    view is wrong for everything away from that point. Not taken for `medium`: a third
    cascade to 400 m, which would draw trees and slopes up to there in the hills' shade:
    its median frame rate in the runs below was 8 percent lower, and the last cascade's
    texel (83 cm) would blur everything near its start. (A fourth cascade to 600 m on
    `high`, rejected here first at 17 percent, was replaced by the longer reach above.)
  - Bias. Bevy's defaults are kept (depth bias 2 cm, normal bias 1.8): the receiver is
    moved along its normal by 1.8 x 1.414 (Bevy's worst-case diagonal factor for the sun)
    x the cascade's texel, the texel being the cascade's bounding diameter over the map's
    size. From the code at the chase camera's 62-degree field of view at 16:9 the texels
    are 0.85, 5.7 and 39 cm on `high` (offsets 2, 15 and 99 cm; before the longer reach
    1.7, 5.3 and 16.8 cm), 4.4 and 24 cm on `medium` (11 and 61 cm). (Before 19 December
    these figures were given at 55 degrees, the orbit camera's.) On a
    slope lit at a grazing angle acne would show first, but there the light falls off
    with the cosine and no striping showed at 08:30, 12:00, 15:30 or 16:00 on four
    slopes. The last cascade's normal offset, 99 cm, is about 8 pixels at its start (95 m)
    and 1.1 at 650 m, at 1600x900 (a pixel is 13 cm at 95 m, 87 cm at 650 m). It moves where a
    shadow's edge falls by up to that much, which was not measured apart; in the 19
    December renders (zoomed crops at 09:30 and 15:00, the 95-140 m band) no acne shows
    and no shadow is visibly lifted off its caster.
  - Cost. Mean frame rate offscreen at 1600x900 on an M5 Max, coast road from km 24.7 on
    autodrive, 2400 frames, 15:30; old and new builds' casting switched by a temporary
    switch, runs alternated, while other sessions loaded the machine (load average
    20-50): median of 8-9 runs `high` 114 fps before and 111 after, `medium` 134 and
    120 (best 188 and 141), the minimap shown (its own cascades, redrawn 20 times a
    second, then drew the ground too; since it sees the flat light's render layer it has none,
    "Performance"). The figures are rough; they stay well above 60.
### The minibus as drawn

`game:` in `assets/cars/berta/car.ron` is the minibus's game side; its limits:

- It is drawn from its file alone (`assets/cars/berta/berta.glb`):
  4.28 m long as the physics, 1.75 m wide over the bumpers (the published
  width; 1.72 m across the panels) and 1.925 m high, on the physics' wheelbase and tracks. It is an original shape
  on published outside dimensions, its proportions measured on a dimension drawing
  (which ones: `models/cars/berta/build/001-build.py`). Its sills
  are at the physics' 0.300 m. The parked vans are il Bus's own file (1477 triangles
  with the wheels, the same shell drawn separately: 1.71 m across the panels, 1.94 m high, sills at 0.24 m).
- It is 2630 triangles: 1316 the body, 22 the glass, 392 the four wheels and 900 the
  cabin with its steering wheel, lever and needle.
- The lowest point of the minibus is the front axle's lower tube (0.22 m, the published 225
  mm), which is drawn only as the physics' links, as dark rods, like every car's
  suspension.
- The wheels are parts on the physics' wheel poses, so the swing axles' camber shows: the
  drawn rear wheels lean as the tail rises and falls (`berta_drawn_where_physics_says` prints
  the range over a short drive). The physics' wheel centres at rest sit 14 mm lower than the
  model's 0.335 m (the tyres' deflection), so the driven body stands 14 mm lower than a parked
  one. The wheels are drawn at the physics' tyre size (7.00-14).
- The glass is the driven cars' one-sided blended glass, in the colour and opacity of the
  file's material `glass` (about a fifth opaque, by eye).
- The contact outline (`contact::CarShape`) is measured from the minibus's file. The physics'
  `skin` points (the outer skin's points for the body's own contact) are measured from the
  minibus's first body, which was built in code, not from the file, by the method of the
  other cars' (see the body contact notes): eight pairs, three of them on the centreline; the
  skin stands at most 3.9 cm past the contact points and tyres (it was 18.2 cm). If the mesh
  changes they are to be measured again (`skin_points_at_their_measured_places` holds the
  measured places).
- The cabin is an original interior, in the file. Estimates, none from a drawing: the eyes
  0.77 m over the driver's cushion and 0.12 m behind the front axle (the physics has the
  driver's mass 0.20 m behind it), the wheel's diameter (430 mm), its column's angle (66
  degrees from level) and its height, the lever's length, the dial's size and place.
  `driver_view_tests` measures on the file what the driver sees. Level road first shows 4.8 m
  ahead of the eyes, 3.7 m ahead of the front bumper, limited by the wiper on the foot of the
  screen's frame
  (`the_bertas_road_shows_over_the_dashboard`). At 1600 x 900 with the HUD on, every mark of the
  dial is in view with the wheel straight, 4 px over the HUD's pedal panel; the foot of the
  dial's housing, under the scale's open part, is 12 px behind that panel, and with the wheel
  turned 68 degrees or more a spoke can pass over a mark (`the_bertas_dial_shows`). The HUD's
  panels in that test are measured on a picture, so another window size or HUD layout is not
  covered by it. The body and the glass are drawn from outside only, so the cabin closes
  itself: `the_bertas_cabin_is_closed` looks from the driver's eyes, from 0.1 m beside them,
  from where they turn to look back and from a passenger's in every direction, and finds a
  face of the cabin, a pane or a pane's frame first. `nothing_flickers_in_the_berta` finds no
  two faces of different colours in one plane, in the cabin or on the body. One dial, the
  speedometer, whose needle follows the sim (`car_view::DialNeedle`); no rev counter in the
  cabin, as in buses of the period, while the HUD's rev counter is the game's own and stays,
  as for la Piera.
- Tunables: `berta::k_radial` is the only thing in this car's tyre data that follows the
  pressure, and the tunable says so. The springs are listed by their torsion rates. The
  common coil spring rates (zero on this car) and the perch offsets are hidden: on a
  torsion unit the perch offset would be an arc at the arm's end, set by turning the bar
  in its splines, and no test has tried it on these two axles. The other common rows are
  listed as on every car and have not been tried one by one on this car's two new axle
  kinds beyond the registry's own test (each reaches the model within its range).
- The self-test's figures and the physics tests' measure different things, so they are
  not compared figure for figure. On the lot's 16 m circle the self-test's 0.69 g is the
  sideways acceleration an accelerometer in the body reads (it includes g times the sine
  of the roll, about 0.08 g at 4.5 deg) held within 1 m of the line with the body's slip
  under 6 deg; the physics test's limit is the centripetal acceleration with the rear
  wheels' slip under 0.15: 0.543 g on a 16 m circle, 0.554 g on 40 m (both printed by
  `steady_state_cornering_and_jacking`). The roll term explains about half of the
  difference; the rest is the two runs' different ends (the body's slip against the
  rear wheels' slip). In braking the self-test stamps the pedal fully
  at 60 km/h and counts a wheel locked at 50 % slip: the fronts lock first, at 0.21 s,
  the rears at 0.47 and 0.59 s (before the load moves forward the front brakes have about
  1.6 times what the front tyres hold off at rest, the rears about 0.75 times). The
  physics tests hold each fixed pedal from the start (at full pedal the fronts lock
  first too) and count a wheel locked when it has stopped; a pedal pressed from nothing
  to full in 4 s takes a rear wheel past 50 % slip first, at 0.83 g
  (`progressive_pedal_which_wheels_lock_first`).
- The engine's voice: the firing frequency follows from four cylinders firing every 180
  degrees; the order weights (with a share at half the firing frequency for the unequal
  pipes of a flat four), the edge, the hiss and the pulse are chosen by analogy with the
  other cars'. They are assumed: no recording was used, and nobody has listened to it
  yet.
- The chase camera stands 8.4 m back and 3.5 m up and looks at a point 1.3 m over the
  road (by eye, for a body 1.94 m high).

### Performance (`bench.rs`, `quality.rs`)

- **Measuring.** `7m --bench` (vsync off, autodrive, timed after the scene has loaded)
  reports frame-time statistics, the main thread's CPU per frame split into physics,
  streaming, HUD and the rest (`bench::timer` around those systems, the rest between
  `First` and `Last`), and what was drawn: triangles and mesh entities of the main pass
  (the camera's `VisibleEntities`) and of the shadow cascades (the sun's
  `CascadesVisibleEntities`), each mesh's triangle count taken when it is added. Bench
  runs keep updating at full rate when the window is not focused.
- **Findings on the development machine** (a laptop with an 18-core CPU
  and a unified-memory GPU, 3200x1800 physical pixels, 4x MSAA, December 2026): every scene ran at 500-570 fps before any change, with 1 % lows of
  300-440 fps and no frame over 7 ms, also while streaming at 150 km/h. The main thread
  needs 1.3-1.6 ms per frame (physics 0.2 ms at 500 fps, about 1.7 ms at 60 fps since it
  ticks at 1 kHz; streaming 0.01 ms). Switching features off one at a time: shadows
  +23 % fps, chunk detail +12 %, MSAA, HUD and a quarter of the pixels within noise: on
  this machine the frame is CPU-bound in Bevy's own per-entity work (visibility, extraction,
  draw submission), which scales with the number of mesh entities in the main pass and
  the three shadow cascades (about 1050 in Castel di Tusa). The drops below 60 fps seen in
  a recorded drive (`drive19_road.csv`: 28 s at 45-60 fps between 120 fps stretches, frame
  times in multiples of the 120 Hz refresh up to 50 ms, near Castel di Tusa) match Bevy's
  default throttling of an unfocused window (at most 60 updates a second, woken early by
  device events) while a wheel kept driving; the game now runs continuously when
  unfocused. (Not proven: the recording does not say which window had the focus.)
- **What changed.** Chunk layers are merged on the worker into draw groups that share
  material, visibility range and shadow casting (`stream::layer_group`: ground, road,
  structures, trees, buildings and walls, props, lights): about 5 meshes per chunk instead
  of up to 13. The ground (terrain, junction surfaces, paint, water) and the lamps no
  longer cast shadows (the sun is 55 degrees up: terrain almost never shadows terrain,
  and flat surfaces cast nothing visible); the road surface still casts on `high` (bridge
  decks). This cut the shadow triangles in Castel di Tusa from 5.7 M to 1.8 M and the
  mesh draws from about 1050 to 600 at the unchanged `high` look. Chunk meshes keep no
  CPU copy (`RenderAssetUsages::RENDER_WORLD`). The presets (`quality::Preset`) set MSAA,
  the shadow cascades, the load radius (`stream::Plan::load` / `unload`), the visibility
  ranges (`Preset::range`), how far the near detail reaches
  (`near`; a change between a reach and none re-streams the scene), the render scale (`Preset::pixel_cap`) and the smoke /
  skid-mark counts.
- **Shadow views.** Bevy builds the sun's cascades for every active camera and culls every
  caster against each of them: the two 2D cameras (HUD, egui), which never draw shadows,
  had boxes as wide as the window in pixels, read as metres, round the render origin,
  holding most of the loaded scene; and the minimap's camera drew three shadow maps of its
  own on each of its 20 redraws a second. `quality::shadow_views_3d_only` drops the
  cascades of cameras that do not draw them, and the minimap sees the flat light's render
  layer, lit by a shadowless sun (minimap, below). Measured with `--bench` on the
  coast road at `high` (3200x1800, 4x MSAA, la Scheggia, `--time 12:00`, 30 s, M5 Max, 19
  December 2026, the same quiet window, three runs each): shadow visible-entity lists 1,295
  a frame (max 1,607) before, 173 (max 196) after, the road view's own; mean 218.5, 217.2
  fps before, 222.6-224.0 after; slowest 1 % 108.5, 109.8 fps before, 135.5-140.2 after;
  95th percentile frame 7.4-7.7 ms before, 5.7-5.8 after. A third run before, 148.5 fps,
  ran while another session compiled and is left out. The worst frame (18-24 ms) did not
  change. Pictures at Castel di Tusa, Finale and Cefalù at 12:00 and 15:45 (1600x900) show
  the same view and minimap; a pixel diff is no help there, two runs of one build differ
  as much (exposure and streaming timing).
- **Paving casts no shadow.** The junction surfaces and their paint (`junction_view`: the
  patches' paving, the kerbed islands, the squares) are a draw group of their own
  (`stream::layer_group`, group 7) that casts no shadow on any preset
  (`stream::chunk_casts`); the terrain, still in group 0, casts under the real sky as
  before. Paving lies on the ground it would shade: its only casting faces are the kerbs'
  15 cm sides, the islands' edges, the faces where a retaining wall crosses a patch and
  the skirt under the verge's outer edge (below the ground), and the thin shadow lines of
  the first three are what goes (the walls themselves, group 4, still cast). In Cefalù's
  old town nearly every street is paving on a 0.5 m raster. Counted offscreen at `high`
  (1600x900, 21 June 12:00, 2026-12-20), the shadow pass of a street view there holds
  2.9 to 3.3 M triangles, where the paving alone had added 4.4 to 5.7 M (Corso Ruggero,
  the cathedral square, the seafront); Castel di Tusa's view 3.2 M, 0.6 M less; the open
  coast road (station 15 000) has no paving and is unchanged at 2.0 M. The main pass keeps
  its triangles and gains a draw in each chunk with paving (12 to 18 in the old-town
  views). The frame rate of the change has not been measured. On `low`, which has no
  shadows, the paving stays in the terrain's group, so `low` draws exactly as before. In
  sunlit views at 15:30 in December the pictures differ in 0.12 % of their pixels, along
  kerb edges and the foot of the sea wall; in the shaded streets not at all.
- **The mid detail** (`road_view::low_geometry`: what `low` draws beyond 50 m of the car, "Near and
  mid bricks" below). Measured per draw group in view at `low` (`--bench` prints the
  main-pass triangles by group at the worst frame), Castel di Tusa's 658 k were 393 k
  ground (terrain about 60 %, village street surfaces the rest), 100 k far field, 57 k road
  and the rest trees, buildings and structures. The mid detail changes only drawn meshes
  (the physics surface and the scene are untouched): terrain at 2 m in the 32 m pieces a
  road or street runs through, elsewhere at most 8 m within 160 m of one, 16 m within
  420 m, 32 m beyond, each piece as coarse as its bound (0.5 m in road pieces, 1.5 m
  elsewhere) lets it ("Terrain resolution" below), no terrain triangles whose corners lie
  1 m or more inside a formation or paving, no skirts on piece edges inside a chunk whose
  neighbour is no coarser; junction surfaces every third raster node (1.5 m; with the
  town work's look, `scene::town_look`, every sixth, 3 m, and every third in a 3 m block a
  retaining wall's cut reaches); the road
  ribbon over two samples where the cross-section, the surface and the level do not
  change; 3-sided trunks and 2-ring crowns; windows without shutters; flat wall tops; the
  far field's 64 m cells only within 3 km and 1 km cells beyond; the load radius 400 m and
  explicit ranges (trees 200 m, buildings and walls 350 m, 200 m with the town work's
  look, props 80 m, the rest 350 m). At `low` the worst view (`low_quality_budget`, the
  23 k of the far field and the car included) is 350 k in Cefalù on the released scenes
  (`scenes-3`) and 366-382 k in Cefalù's old town with its streets and the town work's
  look (full bake of 2026-12-19, over the limit of then); the open road 150-250 k. Scene
  pack 6's figures and today's limit are further down ("Budgets").
- **Render scale.** The 3D camera draws into its own image (`camera::SceneView`) sized to
  the HUD camera's viewport, scaled down to the pixel cap at the same aspect
  (`camera::view_size`): the preset's, or the size the player chose (`screen::SceneSize`).
  `high` has a cap too since 28 December 2026, 3200x1800: over a screen of 6016x3384 a night
  drive ran at 30 to 40 frames a second, in a window of 3200x1800 at 60 (one Mac, that
  day's drives; 60 over the whole screen with the cap: not measured yet). With the main beam
  the same window drew 50 to 55; since then the moon's shadows reach less far, and a night
  drive holds 60 at this size ("Frame rate at full screen").
  A full-size `ImageNode` under the Bevy UI shows the image (linear filtering). The HUD has its own 2D camera (`HudCamera`, the default UI camera, whose
  viewport ends above the telemetry panel), so it and egui stay at the window's
  resolution. With the view within the cap, `fit_view` points the 3D camera
  straight at the window (or the screenshot image) in the HUD's viewport, as before,
  saving the extra pass. The cameras on one target share one MSAA setting (a mismatch
  left the 3D view blank in screenshots); target and size changes mark the camera changed
  before Bevy's camera update so its depth buffer follows in the same frame. Nothing
  projects through the window size: the camera's aspect comes from its target. With
  several views (`views.rs`) each always draws into its own image, at its share by area of
  the pixel cap: cameras on one target share one picture, and the exposure meter, the glow
  and the tone curve work on the whole of it.
- **Minimap (`minimap.rs`).** A view (`views`), orthographic, 300 m straight above the
  car with the car's heading up, shows 400 m (near) or 1200 m (wide) from edge to edge
  (choices; its near plane 1.5 km behind the camera, so hills above it are drawn) in an
  image of its own, the size in pixels of its square in the HUD (a quarter of the HUD's height,
  120-240 UI px, under the frame-rate block, out of the HUD's flow). The marks are the
  HUD's, laid over the picture: the car's arrow in its middle (`hud`), the starts' dots
  (`start_arrow`) and the compass (`instruments`), the last two laid where
  the picture on show has them (`views::Picture::shown`), so they keep to it. Its profile
  (`views::Profile`) has it drawn 20 times a second on the game's clock and off in
  between: an inactive camera is skipped by Bevy's visibility, shadow-cascade and render
  passes, and its image keeps the last picture. The camera sees the flat light's render
  layer (`views::FLAT_LAYER`) and the one with its player's painted dome
  (`views::picture_layer`), not the world's layer 0: every mesh without layers of its own is on
  layer 0 and this one (a required component of `Mesh3d`), the shadow-casting sun on
  layer 0 alone and a sun without shadows (`FlatSun`) on this one, so Bevy gives
  this view no shadow cascades and draws no shadow maps for it (it pairs a view with the
  directional lights whose layers meet its own). Until December 2026 it had them, drawn
  on each redraw: from 300 m up they reached 14-140 m below the camera, so they shaded
  only ground more than 160 m above the car (hilltops on the wide map). With `high`'s
  reach of 650 m under the real sky ("The ground's shadows") they would shade the whole
  map at dawn (renders at stations 2000 and 5200, 07:45, before this change); the map has
  no cast shadows now. One redraw
  cost 0.4-1.7 ms of frame time on an M5 Max (`high`, `medium` and `low`, Finale and the
  km 3 hillside, offscreen 1600x900, every-frame build against the base, best of three;
  another game was running, so the figures are rough), so at 60 fps one frame in three
  carries at most about 2 ms more; at 20 Hz the frame rate was within the runs' noise of
  the base (380 against 407 and 194 against 211 fps on `high`, unchanged on `low`). The
  detail ranges count from this camera too, so on `low` the trees thin out towards the
  map's corners; wide reaches past the loaded chunks at its corners on `low`, where the far
  field shows. U (`Function::Minimap`) or a gamepad's or wheel's D-pad right steps it through
  near, wide and off for the session (`minimap::MinimapMode`, not saved; D-pad up is the
  timed run's restart); the arrow and the dots have the same size in both.
  Not shown on the touch layer (its corner buttons), for the fixed cameras of `--shots
  look` and `--eye`, nor built for the hole detector.
- **Hitches with vsync (December 2026).** A drive at 120 Hz with vsync logged frames of
  25-91 ms and the governor stepped `high` to `low` on a machine that runs the scene at
  500 fps. `--bench-vsync --bench-trace` (every frame, as it was then: its time, main-thread split,
  chunk meshes spawned and their triangles, far-mesh swaps, preset changes, origin
  moves) showed: in a village crawl and at speed the slow frames are almost all single
  missed refreshes (16.8 / 25 ms) with 1.5-3.5 ms of main thread and no streaming in the
  frame or the two before; the parking lot, which streams nothing, had more of them
  (up to 105 ms) while other programs kept the machine at a load average of 9-13. So
  they come from presentation and the rest of the machine, not from the game's own
  work; the game's own spikes were a preset switch (48-58 ms: the re-stream and the new
  MSAA pipelines) and the first frames after loading. The old governor read the 1 % low
  of 3 s windows, which one 50 ms frame drags under 55 fps: it now judges the 90th
  percentile of 10 s windows, leaves out frames with streaming, a preset change, an
  unfocused or resized window, and stops at `medium` on a `high` adapter unless the
  median is under 60 fps. Chunk spawns are also capped at 100 k triangles a frame
  (`stream::SPAWN_TRIS`, at least one chunk). Its steps were never saved
  (`graphics.json` is written only by the drawer row).
- **The reference low end.** The target for `low` (2026-12-19) is the low-end
  reference machine: a Windows office computer about ten years old, an Intel processor
  with its integrated graphics, two cores at about 3.5 GHz. Taken as the weaker of that class (assumed, nothing measured on
  one): a two-core desktop part of 2016-17 with 12 to 24 execution units of integrated
  graphics (roughly 200-400 GFLOPS, a tenth or less of this Mac's), sharing one or two
  channels of DDR4 (about 17-34 GB/s) with the processor, on Direct3D 12 or Vulkan.
  Such a part is bound by per-pixel work and memory traffic, not by triangles, so `low`
  spends on geometry and saves on light: the painted sky (`sky::set_painted`, from
  `quality::Preset::painted_sky`) in place of the real one, which costs every pixel a
  16-bit high dynamic range target and its tone mapping, the atmosphere's sky and aerial
  perspective with their tables computed on the GPU, its environment light, the exposure
  meter's histogram and the glow's chain of passes. What is left is flat colour
  (below) and linear fog, in an 8-bit target without tone mapping, with no multisampling
  and the view at most 1280x720; the car stands on a
  blended patch (`car_view::ContactBlob`, two rings of 4 vertices, one draw). The
  minimap's sun and ambient light are the same on every preset (its colours are not: `low`'s
  materials are flat, and the painted sky's fill light is on the map too). Switching happens at run time
  (`world::switch_sky`, `world::set_sky`): the drawer and the governor change between
  the two skies without a restart, as `quality::tests::low_switches_off_the_shadows_the_samples_and_the_real_sky`
  and `world::tests::low_takes_the_real_sky_off_and_puts_it_back` pin. Two cores also
  leave Bevy's task pools little to spread over: the 6 ms main-thread budget below is
  this Mac's figure, and `--bench-stress` (a processor three times slower) is the only
  stand-in for it.
- **Measured on the low-end reference machine** (an office PC of about 2017 with
  two cores and integrated graphics; 2026-12-19, release 0.3.0's AppImage
  before the painted sky on `low`; Linux, headless; `--bench 30 --quality low
  --scene tusa-cefalu` at 1280x685, no MSAA, 307 k triangles, 75-76 draws, no shadow
  draws):
  - Its integrated graphics: 16.9 fps mean, slowest 1 %
    8.8 fps, frame p50 56 ms, p95 104 ms; main thread 28.8 ms (physics 23.6, HUD 0.75,
    other 4.5). The simulation kept 0.645 of real time: past 50 ms of frame
    (`sim::MAX_CATCH_UP`) the game runs slower instead of catching up. Bound by the
    graphics: the same processor with a discrete card draws a frame in 7-11 ms.
  - The same processor with a discrete card, three runs: 70.8, 109.5 and
    124.3 fps mean, p50 11.4 / 8.0 / 7.1 ms, main thread 13.3 / 8.5 / 7.5 ms. Bound by
    the processor: physics costs about half a core (0.55 ms per 1 ms step, against
    about 0.1 ms on this Mac: a factor of about 5, not the 3 that `--bench-stress`
    assumes). Its slow frames in the timed part are physics catching up after a long
    frame, with no chunk mesh built in them.
  The 6 ms main-thread budget is missed there by the physics alone; the triangle and
  draw counts are not the limit.
- **What each part costs on integrated graphics** (2026-12-19, same machine,
  a Linux build of the experiment branch `bench-light-switches` 60cafab, `low`, the
  coast road, 20 s, `--bench-off` as listed; mean fps, slowest 1 % fps, frame p50 / p95
  / p99 ms, main thread ms with physics in brackets, real-time factor):

  | off | mean | 1 % | p50 | p95 | p99 | main (physics) | real time |
  | --- | --- | --- | --- | --- | --- | --- | --- |
  | nothing | 17.6 | 9.3 | 55.0 | 100.9 | 105.9 | 28.5 (23.2) | 0.673 |
  | sky | 59.6 | 16.0 | 14.5 | 31.2 | 57.0 | 12.7 (8.3) | 0.993 |
  | sky, post | 64.7 | 16.3 | 13.0 | 30.5 | 57.4 | 12.3 (7.7) | 0.990 |
  | sky, post, light | 95.3 | 27.0 | 9.5 | 16.8 | 24.1 | 9.7 (5.1) | 0.998 |
  | sky, post, light, minimap | 99.8 | 33.9 | 9.1 | 15.6 | 20.2 | 9.3 (4.8) | 1.000 |
  | the same at view scale 0.5 | 106.3 | 31.9 | 8.5 | 15.3 | 20.4 | 8.6 (4.2) | 1.001 |

  The real sky is most of the cost: the painted sky alone takes the median frame from
  55 to 14.5 ms and the game back to real time. Tone mapping and debanding are worth
  about 1.5 ms, lit materials about 3.5 ms (and half the slow tail), the minimap about
  0.4 ms, half the resolution almost nothing: with all of them off the processor is the
  limit again (main thread 9 ms). The owner's decision (2026-12-19): `low` on the
  desktop is the painted sky, no tone mapping or debanding, and flat lighting
  (`world::flat_light`: by day every lit opaque material drawn unlit in its own colour; the
  see-through ones (glass, smoke, prints, a translucent body), which take their tint from
  the light, stay lit; no brightness factor:
  the flat colours sit well against the painted sky in the pictures). The web and iPad
  builds keep their lit painted sky (they never draw the real sky, so `flat_light` does
  not run there). Released: 17.6 fps, p50 55.0 ms, 67 % of real time; with these three
  off in the experiment build: 95.3 fps, p50 9.5 ms, p95 16.8 ms, 1 % low 27.0 fps. A later idea, not measured: a
  lit look at near the flat cost by baking the painted sun's term into the vertex colours
  of the static geometry (it is fixed under the painted sky), with only the car lit live.
- **A step up it cannot hold (December 2026).** The low-end reference machine's
  integrated graphics (Linux build of the new `low`, scene pack 4, coast road, 20 s, headless):
  `low` 95.7 fps mean, 1 % low 29.2 fps, frame p50 9.52 / p95 16.46 / p99 24.23 ms, main
  thread 9.69 ms (physics 5.02), 288,620 triangles, 77 draws, 0.999 of real time;
  `medium` 9.6 fps, p50 96 ms, 1.08 M triangles and 2.06 M in shadows, 110 + 144 draws,
  0.367 of real time. A tenfold gap: after two good minutes on `low` the governor stepped
  up, and on `medium` it never judged a window, because its guard against mostly skipped
  windows asked for 15 frames a second (`push` counted frames); the game stayed at 10 fps.
  Now the guard asks that the judged frames cover half the window's time; one window
  under half the floor (27.5 fps) steps down at once (two windows otherwise); a step down
  within two judged windows of a step up ends the tries from below and makes the preset
  that failed a ceiling (`Governor::ceiling`), saved in `graphics.json` with the
  adapter's name and the size chosen for the scene (`ceiling`, `ceiling_adapter`) and applied on the next start
  (`start_under`); a choice in the drawer or another adapter forgets it. A machine like
  this one now spends about 17 s at the higher preset once (5 s hold, about 2 s of
  pipeline building, one 10 s window), and none on later starts.
- **Budgets.** `low` is meant for a low-end Windows office PC (an Intel processor about ten
  years old with integrated graphics, two cores) at 1280x720:
  150 mesh draws, triangles with a target of 400 k and a limit of 450 k, no shadow pass,
  1280x720 shaded pixels, 6 ms of main thread. The bench reports a run over the triangle
  target as "over target" and still passes it; only the limit, and the other budgets,
  fail it (exit code 2). Target 400 k and limit 450 k since 2026-12-19, for the parked
  cars' real bodies on `low` (below), measured on the low-end reference machine's
  integrated graphics (Linux, the lot at `low`, 20 s): as boxes 302,555 triangles, 135.7 fps, p50
  7.10 / p95 9.09 / p99 14.09 ms, main thread 6.37 ms; as bodies 379,574 triangles,
  131.7 fps, p50 7.32 / p95 9.35 / p99 13.00 ms, main thread 6.57 ms; 76 draws both. 77 k
  triangles cost about 0.2 ms a frame there, so the triangle count is not what limits
  `low` on such a chip. Along the route (`low_quality_budget`, scene pack 4) the worst view
  is then 448.1 k, at Castel di Tusa (s 27 026 towards Cefalù), with its street-parked
  cars: 1.9 k under the limit; the target is passed at km 26-27 (by up to 48 k) and km 3-4
  (by up to 13 k). Views inside Cefalù's old town reached about 497 k at `low` in scene pack 4 (bench at
  -10237.58,-2160.62 of that pack), which that drive along the route does not pass: such a view is over the limit, and a
  `--bench` run there would fail; accepted for now (that machine's cost per triangle above
  puts those 47 k at about 0.1 ms), to be settled with the old town's own work.
  Scene pack 6 (2026-12-22): four stretches of the main roads were over the limit: by Cefalù s 3 468-3 498 (460.3 k),
  s 3 819-3 809 (451.4 k) and s 3 857 (454.1 k), and the Busa's s 704-708 (463.7 k; 556.2 k at
  worst on pack 5, which no test held to the limit; `low_quality_budget_busa` does now). Since
  2026-12-24 `low` draws near and mid bricks ("Near and mid bricks" under "Terrain
  resolution"): 442.6 k at worst on the coast's main road (s 3 809) and 439.7 k on the Busa's
  (s 538), at most 86 draws, and both roads are held to the limit without exception; 158 of
  their 39 234 views are over the target. The other streets are counted by
  `low_over_limit_report` and not held.
  Before, the target was 300 k and the limit 380 k (set earlier on 2026-12-19), an
  assumption: on the low-end
  reference machine (two cores) release 0.3.0's `low` view of 307 k triangles ran at 124 fps with a
  discrete card and 16.9 fps on the processor's integrated graphics, so on such a chip the
  frame is bound by per-pixel work and a few per cent of triangles decide nothing; it is
  revisited when `low` holds 60 fps there. Cefalù's old town draws up to 373.6 k (the town
  bake of 2026-12-19, minor roads and tracks drawn to 200 m on `low` with the town look).
  Before, 360 k, the owner's decision of 2026-12-16: about 4 %
  headroom over the worst view on the route with the tight off-road ground bounds
  ("Terrain resolution"), 345.5 k at s 27.0 km driving towards Cefalù, at Castel di Tusa (main: about 301 k
  there, 312 k at its worst anywhere). `low_quality_budget` (no window) counts what the bench counts on a drive along the whole route both ways
  every 2 m (`low_drive`; within 1 k of the bench on its own drive), asserts at most 150
  draws and the limit, and prints every kilometre over the target (300 k then: only
  Castel di Tusa at km 26-27, by 43-50 k, `scenes-3`). Cefalù's streets (full bake of 2026-12-17)
  took the worst view to 429-441 k; the town work's `low` (`scene::town_look`: junction
  paving on a 3 m grid instead of 1.5 m, buildings and walls drawn to 200 m instead of
  350 m) brought it to 343 k. Main's minor roads cut along the ground's 2 m lattice (so
  each piece lies on one ground triangle) took it back to 382 k with the coast road
  baked with the town (2026-12-19; Cefalù's lanes 56 k of layer 2's 81 k in the loaded
  chunks). On `low` with the town look the strips are drawn to 200 m: 373.6 k. Tried and
  dropped: colouring the lanes into the ground's triangles (over coarser ground it breaks
  them up, and with strips kept there the view stays at 366 k), and the paving on a 6 m
  grid (369 k, then 360.6 k with the strips' range, but the ground came through the
  paving's edge in a saw-tooth and opened a hole to the sea). The town work's drawing is held back from the released scenes, which are drawn
  as before, until the town ships in a scene pack. Not done: indexed
  meshes, finer culling of the ground, per-frame spawn and far-field rebuild limits and
  skid-mark updates by segment (the measurements showed no hitch or CPU cost there that
  needed them).

## Real-road scenes (`m7-scene`)

How the roads of the scene bricks before format v12 were made. The baker told of here worked map and heights
together and is no longer in the repository: `bake/...`, `mosaic.rs` and the feature files under
`crates/m7-scene/features/` are in the history up to commit 45e21439, and so are the scene file and the tests that measured it
(`low_quality_budget`, `MINOR_BAKES` and others named with a scene pack or a bake). So is what drew those files alone, named on this page
as it was then: the old streamer (`Streamer::mark_ground`, `stream::far_casts`, `far_ground`, `far_builder`, `walls_centred`), the choice of a
scene's look (`scene::town_look`: today every scene has the town's), the kerb slabs (`kerb_segment`, `wall::KERB`), the village core (`in_core`),
the survey tool `drawn_against_felt_survey`
and `packaging/scenes.txt`. How today's bricks are made and joined is in
`docs/superpowers/specs/2026-12-25-sources-apart-design.md`. What the car feels and the game
draws is as described.

The road scene (`tusa-cefalu`, 29 km) is baked offline into one versioned binary file
(magic `M7SCENE`, format v9; v10 is v9 with the world scene's records; v3 to v8 still read, little-endian, FNV-1a checksum trailer): a 2 m height grid
stored sparsely in 256 m tiles (u16 cm over a base per tile; only tiles within 500 m of a road, building or
minor road; a 16 m far field everywhere else), a 4 m ground-cover grid likewise (32 m far field), the road ribbons as 1 m cross-sections, structures,
junction patches, islands, paint, buildings, walls, signs, guard rails, barriers,
railway, minor roads, trees, scenery, places, a 60 m panorama height field, the lakes
with their levels and a 60 m grid of which lies where, the
roughness spec, start pose and attribution. The game reads only this file. The only
per-scene input besides the data is `bake/spec.rs` (route number, extent: half length
around the origin or two end points; start: the origin or a point and a direction;
reach of the side roads).

- **Frame.** The plane touching the earth at the centre of the S2 level-5 cell (about
  300 km across) that holds the scene (`geo::Tangent::cells`): X east, Y height above sea
  level, Z south there, the same handedness and axes as the lot. Every scene and scene
  brick under one cell shares it, so the pack's file and the bricks are one bake and two
  scenes can meet. The coast road lies about 80 km from its centre: lengths come out
  0.01-0.02 % long and north is turned by about half a degree, both ignored. The game
  draws from a render origin near the car, and builds a scene's meshes from the scene's
  middle (`road_view::scene_origin`), so single precision is never asked for more than
  some 20 km. Up to pack 5 the scenes were in UTM grid metres about an origin of their own.
- **Terrain input (`mosaic.rs`, `bake/input.rs`).** MASE / PST lidar tiles (DTM bare
  earth and DSM first return, 0.00002° WGS84 pixels, PixelIsPoint, −9999 no data) are
  read as one mosaic (any number of tiles on a common lattice; a missing tile is no
  data). Their pixels are a nearest-neighbour copy of a 2 m UTM 33 grid (columns
  repeated about every 8th pixel east–west, rows skipped about every 10th north–south):
  `Mosaic::lattice` finds that grid's phase from runs of equal neighbours, and
  `reconstruct` recovers its node values (skipped rows by cubic interpolation along the
  column); the scene grid is laid on those nodes. Without such a lattice the mosaic is
  sampled bicubically (bilinear next to no data). The regional SITR model is only a
  comparison input (`--compare-sitr`). nDSM = DSM − DTM feeds bridges, buildings and
  vegetation.
- **Network (`bake/network.rs`).** OSM ways split at shared vertices form a graph. The
  route: the ways with the route's `ref`, the two ends farthest apart, the shortest path
  each way allowed by `oneway`; the centre line is the midpoint of the two directions
  where they run apart (dual carriageway, median from their separation). Links and side
  roads (motorway … tertiary and `*_link`) connected to the route are followed up to a
  path distance (260 m; a barrier there, moved to 10 m before the far end of a tunnel or
  bridge it falls in) and joined into ribbons at nodes where nothing else meets, or along
  the same OSM way. Priority: route, then two-way before one-way, more lanes, longer.
- **Ribbon.** The OSM line is resampled at 1 m and smoothed with a "twicing" Gaussian
  (σ 8 m route, 3 m links; keeps circles and straights, removes the polyline corners).
  Each section carries centre (x, z), right normal, height and gradient, asphalt half
  widths, verge, crown, crossfall plane, median half width and flags (markings, closed,
  retaining wall left / right, attached end). Between sections the surface is the ruled
  quad `C(t) + d N(t)` (inverted in closed form, located through an 8 m cell index that
  stores a starting segment per pass of a road through the cell, up to 8, the nearer pass
  winning at lookup: with one per road, the ground between a hairpin's two legs took the
  embankment of the leg nearer each cell's centre, in faces of up to 5 m along the cell
  lines at the route's hairpin at km 1); the centre height is a
  cubic Hermite (C1), the cross-section a smooth crown (rounded |d|), the superelevation
  plane, and a 4 cm drop from the asphalt edge to the verge over 0.4 m.
- **Profile.** Median of five terrain samples across the road; inside OSM tunnels and
  bridges a straight line between their ends; morphological closing (60 m) to fill dips;
  a 10 % gradient cap; twicing Gaussian σ 12 m, then σ 4 m. The closing extends the
  line past its ends by point reflection (a truncated window would flatten a sloping
  road's last 30 m). Inside OSM tunnels and bridges of the route, too, a straight line
  between the ends. A link's profile is pinned to the surfaces of the ribbons before it
  wherever it runs on their formation, and up to 3 m past an earlier ribbon's end (where
  the two continue each other at a fork; without that their own ground fits met up to
  2.5 m apart at the shared node); the correction is interpolated between those points,
  faded over 40 m beyond. A closed ring (a roundabout drawn as one way) gets a periodic
  profile and its pins are interpolated around the ring (no step where its ends meet).
- **Composition (base level).** The highest-priority road whose formation (asphalt +
  verge) contains the point gives the surface; embankments are applied in reverse
  priority as `edge + m tanh((ground − edge)/m)` with `m` = 0.65 × distance from the
  formation edge (slope at most 1:1.5; 40 × behind a retaining wall and at a tunnel
  portal: near vertical), fading into the natural ground between 14 and 24 m (less on the
  inside of tight bends). Where formations of several (non-street) ribbons overlap at
  heights less than 0.8 m apart (`shared_plane`: lanes fanning out beside a node or a
  deck), the surface is their blend, each weighing in over 3 m inside its formation edge
  and over 4 m before its ends, faded out from 0.4 to 0.8 m away from the blend (a ribbon
  passing over or under has no say); on the route's asphalt the route alone. A
  higher-priority ribbon's embankment over such an overlap is eased in over 3 m past its
  edge. Before, the first formation's surface alone met the next at each formation edge
  in steps: around km 11.6 (deck group of roads 25, 26, 29, 44) 676 paved steps over 3 cm
  per 0.25 m (209 over 3 cm against the local grade, up to 0.096 m, e.g. 0.085 m at
  (-2896.5, 540.0)), now 4 over 3 cm against the grade (0.05 m, inside patch 23 at
  (-2895.0, 533.6)). The ribbons draw this surface too (`road_view::road_y`; their
  markings likewise), each marking piece only where its ribbon owns the surface, a quad
  left to another ribbon only if that one owns its centre and all four corners (by the
  centre alone, slivers of ground showed between overlapping ribbons). A verge within
  1 m of another lane's formation at its height is a paved gore; a group deck's abutment
  top is asphalt 6 cm under the deck level across the deck's width (between members
  diverging beyond the end line it showed as pale concrete wedges).
- **Junctions (`bake/junction.rs`).** Where formations of different ribbons come within
  2 m of each other, a 0.5 m raster patch over the area (+14 m) replaces the composition,
  blended back over its outer 6 m. Paved = union of the ribbons' asphalt, closed with a
  2.5 m disc (fillets). Enclosed unpaved components are islands: kerbed (0.15 m, analytic
  polygon at run time, so the kerb face is sharp) where the orthophoto shows no asphalt
  colour, hatched paint otherwise. Paved height = weighted mean of the ribbons' design
  surfaces (weight falls off over 2 m across each asphalt edge and over the last 12 m
  before a ribbon's end; the route weighs 4×), extended over fillets and islands by
  pull-push. Where the contributing ribbons' design heights differ by Δ (short town
  streets pinned between roads at different heights), that surface is smoothed with a
  Gaussian of σ = Δ / (0.08 √(2π)) (up to 8 m: a step Δ becomes a slope of at most 8 %),
  spread to 2σ around the overlap and varied smoothly (a blur pyramid at 0.5-8 m,
  interpolated); elsewhere the design surfaces are kept exactly. Around it the
  embankment rule from that surface. The signed
  distance to the paved edge is stored too (analytic near the ribbons' straight edges,
  raster elsewhere, blurred). Paint: each ribbon's lines where they do not lie on another
  ribbon's asphalt (edge lines that do become broken lines), the median hatching, stop
  and give-way lines at tagged OSM nodes where the tagged ribbon's centre enters the
  other road's asphalt.
- **Group deck crossfall (`structures::cross_hold`).** Where the plane fitted through a
  deck group's members falls more than 5 % across the group's axis, the two outer members'
  profiles are moved towards each other by up to 0.2 m over their decks (to 4.5 %), eased
  back over 30 m or to their ends (finished 16 m short of an end where 10 m of ease are
  left: a ribbon still lifted inside the junction patch levelling its end met the patch's
  surface in kinks of up to 0.13 m), before the plane is fitted. At km 11.6 the members'
  heights at mid-deck were 9.94 (road 25), 10.31 (44), 10.55 (29), 10.84 m (26), 7.4 %
  over 12.2 m; now 10.12, 10.35, 10.50, 10.67 m (road 25 +0.2 m eased over 13 m towards
  patch 23, road 26 -0.2 m over 18 m to its end at the node), 4.5 %; the node plane beside
  it falls 3.0 % (was 5.2 %); steps over 3 cm against the grade per 0.25 m in the deck
  cluster: none (was 1).
- **Nodes next to a structure (`structures::match_nodes`).** Patches keep clear of bridges
  and tunnels, so where three or more ribbons end within 18 m of a structure end no patch
  levels their meeting. There the sections of the meeting ribbons and of the ribbons
  passing within 12 m are blended into one plane (least squares through their surfaces
  within 7 m of the node, the structure's own ribbons weighing 4x): all of it within 7 m,
  eased back to each ribbon's own surface by 16 m; a structure's ribbon is left alone within
  3 m of its structure. On Tusa - Cefalu one node, (-2891.0, 534.3) at km 11.6 (roads 26,
  29, 32, 35, 36, 42, 44; plane 5.2 % fall): before, the ribbons' own crossfalls met there in
  steps of 0.1 m per 0.25 m in the physics and 0.19 m per metre at patch 23's edge, and the
  drawn ribbons showed the steps as grey facets and slivers. The app draws no repair tint
  where a ribbon's surface is shared (within 15 m of its structures, on another ribbon's
  formation, in a patch: drawn at the ribbon's own design height it floated over or sank
  under the surface drawn there), no skirt under a formation edge lying on another
  ribbon's formation, and a group member's ribbon runs 3 cm onto its group deck (it
  stopped 2 cm short of the end line, and the abutment's top showed through as a light
  line across the road).
- **Levels (bridges, tunnels).** A bridge or tunnel cuts its ribbon's formation: the
  base level there is the real ground (valley, hill; with the end cones of the formation
  as abutment / portal faces), and the ribbon's surface within the structure's half
  widths is a level of its own. The base is kept at least 1.2 m below a deck and at least
  bore height + 0.5 m above a tunnel floor (vertical abutment and portal faces). The
  drawn terrain keeps that too beside the bore: every terrain vertex between a road
  tunnel's portals within 3.5 m beyond its walls (`road_view::BORE_BAND`) stands at least
  0.5 m over the crown (`Portals::over_bore` in `terrain_y`); a triangle from the raised
  ground over a shallow bore to a low vertex beside it had cut through the vault's upper
  corner, hill through the roof seen from inside (test `no_terrain_in_tunnel_bores`).
  The strips of earth under the edges of the drawn ground, 20 m deep under a cell's, end
  at the tunnel's roof (`Portals::strip_foot`): through a hill thinner than that they had
  hung into the bore (test `every_tunnel_is_clear_to_drive_and_see_through`, over every
  tunnel of a folder of bricks).
  `height(x, z)` is the top level; `height_near(x, z, y)` the highest level not more
  than 0.6 m above `y`, else the lowest; the car queries every contact point with its own
  height, so on a deck it stays on the deck, off the deck's edge it falls to the valley,
  in the bore it drives on the floor under the hill. Parapets and bore walls are wall
  obstacles. Detection: OSM `bridge` / `tunnel` tags; with a surface model, deck evidence
  along the profile: at two or more of five offsets across the asphalt the DTM is more
  than 1.5 m below the road while the first-return surface is within −0.6..+1.0 m of it;
  runs (gaps up to 4 m closed) of 6 m or more are bridges (piers ≤ 25 m apart), 2–5 m
  culverts; a dip without a deck is fill. Without a surface model: a profile more than
  2 m above the ground for 8 m or more is a bridge, a shorter dip over 1 m or a waterway
  crossing a culvert (the road stays on its embankment). The deck height: on the route as
  on the links, the profile runs straight over each OSM bridge, from where the bare earth
  meets the first returns again (each OSM end moved out by up to 25 m while the DSM still
  shows the deck above the DTM; the DTM sags under a deck's last metres), so the deck is
  at the height the lidar sees it, not run down into the valley; the structure's ends then
  follow the deck evidence (trimmed by up to 20 m where the road is still on the ground,
  extended by up to 25 m). Motorway viaducts run straight between their ends, an end over
  a valley (a way forking mid-viaduct) taking the DSM's deck height. **Ground under the
  decks** (`ground::under_decks`, before anything samples the grid): per deck station the
  ground in a band 6–30 m beyond the footprint (+4 m) is read on both sides; where both
  medians lie more than 2 m below the deck's underside (a valley, not an embankment),
  footprint nodes whose DTM is within 2.2 m of the deck top and whose DSM is within 1 m of
  the DTM (the bare-earth filter kept the deck) are removed, grown by one node, and filled
  harmonically (Gauss-Seidel, 400 sweeps, never raised) from the ground around them. Where
  an OSM waterway crosses a deck, its bed under the deck (footprint + 6 m) is made
  monotone (the lowest ground within the bed half width, never rising downstream, from
  80 m upstream) and carved flat 1–4 m either side of the line with 1 : 1 banks. River
  and stream beds are the `Gravel` cover class (dry: the torrents carry water only after
  rain; OSM `intermittent` is reported, not drawn differently): within 30 m of a river,
  10 m of a stream, where the ground is at most 1.5 / 0.8 m above the bed and the
  orthophoto shows bare ground (bright, not green), plus the flat bed itself.
- **Retaining walls.** Where the bare-earth ground 2.5 m beyond the formation edge is
  1.5 m or more above the road edge and rises at least 0.75 per metre between 0.5 and
  2.5 m (a 2 m model smears a vertical face to about that), over 8 m or more (gaps up to
  5 m closed): a wall at the formation edge, its top level with the ground behind it
  (the lidar's ground 2.5 m behind, at least 1 m and at most 8 m over the edge), so the
  earth drawn from its top meets the ground held without a rim (the strip between Via San
  Giovanni Bosco and the SS113 at Cefalù rises to the SS113's level and no higher).
  The wall goes on where its cut is still held (`terrain::wall_weights`,
  `SceneTerrain::taper_walls`, baked with the other walls): through gaps of up to 12 m
  between two walls (`WALL_BRIDGE`: a vertical cut, no slot of eased ground between two
  wall ends), and for `WALL_TAPER` = 10 m past each end, its top stepping down linearly
  to the verge (trimmed where under 0.3 m stands); the cut there is vertical up to the
  wall's share of it and takes the open slope above, so no end face stands proud of the
  ground and no vertical face of ground runs up the hill from a wall's end.
  Abrupt faces of shaped ground beside the route (`steep::route_faces`, after the walls
  above): where the ground off every formation, patch and deck falls more than 3 m per
  metre between points 1 m apart along road 0 (and the lidar's own ground does not), the
  faces on a 0.5 m lattice within 12 m are grouped by place and by the direction they fall,
  and each group gets a retaining wall along its middle line, top 0.1 m over the high
  ground, foot 0.3 m under the low, carried on past either end while 0.4 m or more stands
  (its top following the high ground down: tapered ends). Not within 12 m of a tunnel's
  ends, not along walls already there, and a face falling along the road (a fin across the
  slope) only at a bridge's end reaching the formation or carrying on a wall that holds
  ground (a portal's, wing or abutment wall). On Tusa - Cefalu 10 walls (243 m), among them
  the fill cut off at the deck over the railway's portal at km 24.4 (8147, 1223), its 7 m
  face to the cutting floor now a wall along the cutting top and round the corner to the
  abutment, and one wall each along the line between the km 1 hairpin's legs. Of the 21
  faces the scan found beside road 0, 8 are left not held by a wall: the two road
  tunnels' portal cuts (4, meant), a gully at km 12.76, and single ones at km 9.33, 12.46
  and 12.61. Drops at the formation's edge (second pass of `route_faces`): where the
  ground falls `EDGE_DROP` = 2.5 m or more over 1.5 m somewhere in the first 5 m past
  road 0's formation edge, the lidar's own ground falling less than half that, a wall
  stands at the top of the steepest fall along every run of 4 m or more (stations 1 m
  apart), top 0.1 m over the ground above, foot 0.3 m under the low, carried on while
  0.4 m stands; not near tunnel or bridge ends nor along walls already there. 11 walls
  (221 m), among them km 12.61 (-1898, 459) beside the railway cutting. km 9.33 is the
  4.8 m step at the far end of the level-crossing yard 23 m off the road, held by the
  9.5 m wall at (-4897, 154) from the route side; km 12.46 is the lidar's own rock cut
  above a long wall (both left).
- **Buildings and vegetation from the lidar (`bake/features.rs`).** OSM footprints
  without a height tag take it from the nDSM above the floor inside the footprint (1 m
  grid, 1 m inset): the top is its 90th percentile; a 90th − 10th spread under 0.4 m
  (over 60 m²) or a flat roof tag gives a flat roof at the top, else a pitched roof
  rising spread / 0.8 (0.5–3 m). Raised blobs within 150 m of the route (nDSM > 2.5 m,
  40–600 m², short side ≥ 4 m, at least 60 % of the bounding rectangle, at least 35 % of
  the cells planar: second differences of the DSM under 0.35 m) that are clear of roads, rails, decks and OSM
  buildings become flat or gabled boxes. An open shelter (a roof on posts) stands on
  posts under its own footprint (`features::shelter_posts`): one 0.3 m in at each convex
  corner where the outline turns by more than 35 degrees (`POST_TURN_DEG`, a choice: a
  12-sided ring is drawn round, an octagon's corners are corners), more along the edges
  so that none is over 8 m from the next, all at least 2 m apart (`POST_GAP`, a choice;
  on a roof narrower than that and the insets its width less the insets, 1 m at least, so
  a bus shelter keeps its four corners), and near the extreme vertices along and across
  the ridge where fewer than two are left (a sliver, a round ring). On the baked scenes:
  111 posts under 16 shelters at tusa-cefalu, 2806 under 525 at busa (108 and 2886
  by the earlier rule, posts at the corners of the rectangle round the footprint, which
  stood outside an L-shaped roof). Trees: local maxima of the canopy height
  (> 3 m, at least 3 neighbours above half height) with the crown from the height;
  shrubs: one per 3 × 3 cell block at 0.7–3 m; the species from the OSM land cover;
  none on formations, rails, decks or viaducts. Without a surface model the old cover
  scatter is used.
- **Roughness (`rough.rs`).** ISO 8608 displacement PSD `Gd(n) = Gd0 (n / 0.1)^-2`,
  Gd0 = 32e-6 m³ (the class A/B boundary; IRI 2.6 m/km on the golden quarter car): long waves
  0.01–0.2 cycles/m per road on two wheel tracks at ±0.9 m (seeded sums of sinusoids in
  s, partly coherent between the tracks), short waves 0.2–2 cycles/m as a 128 m periodic
  2D texture (FFT, 0.125 m), repair patches (6 per km, 2–15 m long, ±2–5 mm, 0.2 m edge
  ramps). It fades out 0.3 m past the asphalt edge; junction patches
  get the texture only. A global scale (`set_roughness`, `--road-roughness`) applies to
  physics and rendering alike.
- **Stone setts (`setts.rs`).** A stone street, the junction pieces that are its own and
  a square paved in setts are one paving of small granite setts laid in fans, described
  once: which stone lies at a place (across, along) and how high its top is there. The
  terrain reads it for the height the tyres meet, the picture for the pattern it draws
  (`setts_view.rs`), the sound for the pitch of its rumble.
  - *The laying.* Bays 1.2 m wide across the paving; in a bay every row is the same arc
    (chord 1.2 m, rise 0.25 m), one row 0.10 m further along than the last, so the rows
    of neighbouring bays meet in cusps; along a row the stones are cut at places of
    their own (13 to a bay, each row its own stagger), every other row starting on a
    longer stone, so no joint runs through. Joints 10 mm wide, their bed 6 mm under the
    tops; a top falls 3 mm from its middle to its edge, which is rounded over 6 mm;
    neighbouring tops stand up to 2 mm apart. Pitch, joint width and the fans' chord and
    rise are published sizes of small setts and of segmental fans; joint depth, crown,
    arris and lipping are estimates from the owner's look reference, flagged in the
    module's header. The pattern repeats every 4.8 m by 4.8 m (2,456 stones).
  - *Where a point lies on it* (`SceneTerrain::sett_place`). On a street: across is the
    offset from the centre line, along the whole road's station, so the fans run with
    the street through its bends and its junctions, the same in the pack's scene and in
    a brick; past a street's end the last section is carried straight on. On a square:
    the scene's metres, the fans running north.
  - *What the tyre meets* (`setts::felt`). The stones' height averaged over 33 mm, the
    spacing of the tyre model's contact rays, so no ray falls into a joint the tyre
    would bridge: from 5.4 mm under the tops' level to 0.8 mm over it (6.2 mm peak to
    peak, 1.4 mm rms, at most 1.0 mm of step in 5 mm; measured over one period). It is
    added to the street's waves, which on stone are the scene's own scaled to ISO 8608
    class C (`STONE_GD0` 256e-6 m³: a published survey of stone pavements puts them in
    classes C to E, and a kept village street is assumed at the smooth end), without
    the asphalt's repair patches. Measured on the 776 m of stone streets between
    junctions of the coast road scene: Gd(n0) 281e-6 m³, and the stones' line at
    10 cycles/m stands 159 times over its neighbours in the spectrum. Inside a junction
    the surface is the junction's own with the short waves and the setts.
  - *The picture* (`setts_view.rs`). One period of the paving as a pattern made in
    code, each stone in a flat tone of its own and earth in the joints: 1024 texels
    (4.7 mm each, a joint two texels) read with 16 samples along the steepest direction
    on `medium` and `high`, 256 texels and one sample on `low`. Every triangle laid in
    setts is placed by `sett_place` at its corners, on the paving the terrain has under
    its middle. Between the corners the pattern runs straight where the street bends:
    in the two old towns 99.9 % of the triangles' middles lie within 30 mm of the
    terrain's place, on `low`, whose triangles are up to 3 m long, 99 % within 0.25 m.
    Where a road turns from stone to asphalt the picture changes within 0.5 m of where
    the tyres do.
  - *Speed.* A physics step reads the ground some 1,600 times, in the old towns nearly
    always in a junction's core, so what the setts add to one reading decides the step
    rate. Each cell of a junction's raster (0.5 m) remembers whose setts lie on it the
    first time it is asked (`lay_cell`), and then the point's place on that street,
    without locating the street again (`cell_felt`): where the cell lies in one of the
    street's sections, as the second-degree surface through the place at nine points of
    the cell, held to the street's own within 0.1 mm at eight points between (0.06 mm of
    height at the setts' steepest, and checked over every such cell of the scene on a
    9 by 9 grid); where a section's line crosses the cell, from the section alone
    (`walk_place`), which gives the very place the location does. A cell at the
    street's edge or end, and a seam between two streets, locates as before. The
    height is then one lookup in the felt tile. A reading on setts in a junction's
    core takes about 50 ns against 15 ns on asphalt (development machine, one core).
    With every obstacle of the village la Scheggia's physics runs 11,100 steps
    a second on Via Castello's setts and 9,100 on Via Messina's (the floor is
    5,000; 18,200 on Via Nazario Sauro's asphalt; one run varies by a fifth).
  - *What the car does on them* (`setts_drive_tests.rs`). At 30 km/h over 100 m of a
    stone street (Via Carlo Ortolani di Bordonaro in Cefalù) against 100 m of the main
    road's asphalt, the standard deviation of the front left wheel's load is 222 N
    against 64 N on la Scheggia (road setup) and 126 N against 53 N on la Piera;
    of the rack torque at the column 0.44 against 0.14 N m and 0.10 against 0.04 N m.
    Measured on scene pack 6; the test drives a made-up lane and main road, straight and
    level, and holds them within a third.
  - *Frame rate.* Offscreen at 1600x900 on the development machine (Apple M-series
    laptop), from Via Castello and from Via Vittorio Emanuele, with the pattern read
    with 16, 4 and 1 samples: 160/151, 160/152 and 160/152 frames a second on
    `medium`, 136/125, 141/126 and 140/125 on `high`; a build of the day before
    without setts 159/154 and 139/127. The filtering costs nothing that this
    measures, so 16 stays. Not measured on other graphics hardware.
  - *Where setts meet asphalt.* The tyres meet no lip: along a road the stone's waves
    and setts are eased in over the one segment between a stone section and the next
    (`Lateral::stone`), in a junction over one cell of its raster (0.5 m) towards
    asphalt (`patch_felt`). Measured: the largest change of the roughness in 1 cm is
    1.7 mm along the roads and 0.8 mm across 58 junction seams; it was 9 mm. Towards
    kerbs and verges the setts are not eased, and a pocket of asphalt smaller than a
    raster cell between setts keeps its edge.
  - *Grip.* `STONE_MU` 0.85 of asphalt's, an estimate: a tyre's friction on dry granite
    setts has not been found published (pendulum slip tests of textured granite paving
    read about 0.9 dry and 0.6 to 0.75 wet in their own units, with a rubber slider).
  - *Not modelled.* Rain on stone (polished granite loses most of its grip when wet),
    other pavings (slabs, river cobbles, concrete blocks), a stone's tilt and cleft
    texture, wear in the wheel tracks, the kerb stones and gutters of a real street.
- **Grip.** `mu_scale` / `mu_near`: asphalt 1.0, paint 0.9, packed gravel 0.78, verge 0.72, kerb and island
  0.5, loose gravel 0.66, grass 0.50, scrub 0.45, orchard 0.5, sand 0.35, wetland 0.3, sea 0.3 (off the
  road most of these grounds are soil, `Surface::soil_of`, where the soil's strength sets
  the forces instead).
  `flat_region` stays `None` (nothing is flat), so every tyre uses the enveloping contact.
- **Speed.** A lookup locates the point on every road in its cell (closed-form quad
  inversion, cross-section cached in the hit); cells with one road and no patch take a
  fast path, and inside a patch's core the raster alone answers. About 30-60 ns per
  height query; 10-12 k physics steps per second on the road (one core, release build).
- **Terrain resolution (`road_view::piece_lod`).** Off the road the tyres feel the 2 m
  lattice (`SceneTerrain::natural`: the lidar grid taken at world multiples of 2 m, two
  triangles per cell split along the same diagonal as the mesh), so the drawn terrain
  must not stand over it, or the wheels sink into the drawing. The 32 m pieces a road
  runs by are drawn at 2 m (within 45 m of one; on `low` those it runs through). Any other
  piece is measured once, when its chunk is built on a worker, against its 289 lattice
  heights at 16, 8 and 4 m, never coarser than its distance from the roads allows (16 m
  beyond 420 m, 8 m beyond 160 m, 4 m nearer; at most 4 m within 6 m of the railway, not
  on `low`; on `low` 32 / 16 / 8 m beyond 420 / 160 / 0 m).
  - *Per vertex.* A coarse triangle's corners are lattice nodes and it is a union of 2 m
    triangles, so how far it stands over the lattice is largest at a node (`piece_error`,
    exact). Each vertex is lowered by the most any triangle touching it stands over the
    lattice; a lowered triangle drops by a weighted mean of its corners' drops, each at
    least its own, so it nowhere stands over the lattice. A resolution is allowed when,
    so lowered, no triangle runs more than the piece's bound under the lattice at any node
    (`lowered_within`, exact), no lattice node on dry land (its terrain height at or over
    the sea) is drawn under the sea (a lowered shore drew land under the sea plane: the
    same exact check at every node), and no border vertex drops more than the smallest
    bound of the pieces meeting there or under the sea (`vertex_cap`). A border vertex shared by two pieces
    takes the larger of their drops (`node_drop`), so they share it and the skirts close
    the border as before; a piece's resolution is checked against the largest drop any
    allowed resolution of each neighbour may give its border (`others_drop`), so the bound
    holds on borders too, whatever the neighbour is drawn at. One rock or terrace edge
    lowers only the vertices around it.
  - *Bounds.* 5 cm on medium and high (`GROUND_BOUND`): what grass and a sidewall hide at a
    wheel, a choice. On `low`: 0.5 m in the pieces a road runs through, and so at most
    0.5 m for a vertex on their border (`LOW_ROAD_BOUND`), 1.5 m elsewhere (`LOW_BOUND`).
    These are the mid detail's; near the car (below) `low` keeps to the 5 cm.
    They cost triangles: `low` had a triangle target of 300 k (the original budget,
    `bench::BUDGET_TRIS_TARGET`, 400 k now) and a limit of 360 k (450 k now; `BUDGET_TRIS_LIMIT`, the owner's
    decision of 2026-12-16, rather than looser bounds that let the car float over the
    drawn ground). `low_quality_budget` counts what `--bench` counts: a drive along the whole route both ways every 2 m,
    the chunks loaded as the streaming loads and drops them (350 m in, 550 m out), the
    chase camera's horizontal view against each draw group's bounding box, the visibility
    ranges to the box's centre, and the far field, car and effects at the 23 k the bench
    measured. On the bench's own drive at Castel di Tusa (s 26.7-26.1 km, towards Cefalù) it counted
    302.4 k where the bench measured 303.2 k, every draw group within 1 k. (The earlier
    count, from a few points with the camera at the car, chunks within the load radius
    only and a 20 k allowance, said 294 k there.) Worst frame, against 274 k on main on the
    bench's drive by the bench:

    | beside a road | elsewhere | bench's drive | whole route |
    |---|---|---|---|
    | 0.5 m | 1.5 m | 302 k (chosen) | 345 k |
    | 0.5 m | 3 m | 299 k | 336 k |
    | 1 m | 1.5 m | 300 k | 341 k |
    | 1 m | 2 m | 296 k | 331 k |
    | 1 m | 3 m | 293 k | 327 k |
    | 1.5 m | 3 m | 292 k | 325 k |
    | 3 m | 3 m | 290 k | 323 k |
    | 1.5 m | 6 m | 289 k | 322 k |
    | 0.5 m within 64 m of a road, else 1.5 m; 3 m beyond 64 m | | 302 k | 340 k |
    | no bound | | 287 k | 319 k |
    | 0.5 m, 1.5 m, dry land not kept over the sea | | 286 k | 333 k |
    | 1.5 m, 3 m, dry land not kept over the sea | | 273 k | 309 k |

    Keeping dry land over the sea costs about 20 k on Cefalù's shore (it asks 2 m of every
    piece the shoreline crosses); it stays, as the review asked. The whole route is over
    the 300 k target only at Castel di Tusa (km 26-27), by 42-46 k: 342 k at s 26.3 km
    towards Tusa, 341 k at s 26.8 km and 345.5 k at s 27.0 km towards Cefalù, 14.5 k under the
    360 k limit. It was over the target there before the terrain work too (64a83c1: 312 k
    at s 26.3 km towards Tusa, 301 k at s 27.0 km towards Cefalù, by the same count every
    10 m), from its streets, junction paving and buildings; no bound brings it under. The
    test asserts the limit on the whole route both ways and prints every kilometre over
    the target with its margin. In scene pack 6 three stretches of the main road by Cefalù
    (460.3 k at worst) and one of the Busa's (463.7 k) were over the limit. With near and mid bricks (below) no view of either main
    road is over it.

    The 2 m lidar is rough (field walls, terraces, rock, town edges), so most pieces need
    2 m for any bound under half a metre. On full geometry the bound hardly changes the
    count: the worst view on `high` (900 m of chunks, the chase camera's wedge) is 1.40 M
    triangles by distance alone, and 1.85 M at 5 cm, 1.84 M at 10 cm, 1.82 M at 20 cm,
    1.79 M at 30 cm (terrain 0.73 M before, 1.03 M at 5 cm). Its frame rate has not been
    measured on a window (`--bench`).
  - *Near and mid bricks (`place`, `choice`).* A level whose near detail has a reach (`near` in
    `assets/quality.json`: 50 m on `low`, none on medium and high, which are near everywhere)
    draws everything within it as `high` does: the ground, the roads and paving, walls,
    buildings, trees; but for the beds of steep rock, which would come and go at 50 m from the car along a cliff. Beyond it is in the mid detail, and past the loaded chunks the far field.
    A chunk near a car is cut in 4 by 4 bricks of 64 m (S2 cells of level 17 in the world scene),
    each built near and mid; each thing stands in one brick, the same in both. A view draws a
    brick near while any of it is within the reach of the car it follows, and until 16 m
    farther out (`HYSTERESIS`, assumed). Within 150 m of the car (`place::OPEN`) the mid detail is
    drawn in bricks too, farther out in quarters or whole chunks. Bricks are built within
    150 m beyond the reach (`stream::CUT_AHEAD`, assumed: 3 s at 50 m/s), uploaded over several
    frames and shown together; until then the chunk is drawn whole, in the mid detail.
    Cutting a chunk takes 0.65 s of a worker's time in Cefalù, 0.4 s at Castel di Tusa and
    0.1 s in the country (this Mac, caches warm), in three parts none longer than building a
    chunk whole; the browser runs them between frames.
    Counted on scene pack 6 along both main roads both ways, every 2 m (`low_drive`; target 400 k,
    limit 450 k, 150 draws):

    | mid ground in bricks to | coast: worst, views over target, draws | Busa: worst, views over target, draws |
    |---|---|---|
    | 150 m (chosen) | 434.6 k, 83, 89 | 433.8 k, 58, 78 |
    | 100 m | 437.9 k, 88, 81 | 433.8 k, 70, 70 |
    | 75 m | 437.9 k, 99, 76 | 442.9 k, 126, 68 |
    | 50 m and less | 437.9 k, 104, 76 | 455.3 k, 162, 65 |

    With a building's fronts the same in both details (counted after this table, at 150 m): the
    coast 441.5 k, 86 views over the target, 89 draws; the Busa 439.7 k, 72, 78. With each
    chunk's guard rails one mesh beside its bricks (`rails_view`): the coast 442.6 k, 86 views,
    86 draws; the Busa 439.7 k, 72, 77; with every rail of the scene bent, 445.0 k and 439.7 k
    (`low_with_every_rail_bent`).

    An earlier count, every 10 m and without skirts, chose the size: with the near detail to
    50 m, bricks of 128 m drew 503 k at worst on the Busa and 523 k on the coast, bricks of
    64 m 366 k and 401 k.
    Two details side by side leave no hole: every brick hangs skirts on all its sides, road
    pieces and paving are drawn in their finest pieces where they cross a border, and the
    ground is at most 1.5 m under the lattice on it. Tests: the near bricks are the near chunk,
    triangle for triangle (`the_near_bricks_are_the_near_chunk`); seen from above no spot by a
    border is bare (`bricks_in_two_details_leave_no_hole`); each view has one place over every
    spot (`each_view_has_its_own_detail_of_the_same_bricks`). Skid marks off the road are laid on
    the near ground, so far behind the car they can stand up to 1.5 m over the mid one. The
    detail follows the car, not the camera: a camera set down elsewhere sees the mid detail.
  - *Cypresses (`models/trees/cypress/`, `road_view::tree`, kind 2).* Where the set of bricks has the model
    `overrides/ours/models/cypress.glb`, the near crown is its six-sided spindle: rings
    at 0.03, 0.30 and 0.70 of tree height with radii of 0.045, 0.075 and 0.050 of height,
    then a point at full height (30 triangles). Without it, it is the cone built in code, 0.26 of tree height
    across at the foot (6 triangles). The model's width comes from seven cypresses on Arco's castle rock,
    measured by eye in a contributor's photograph (24 December 2026, 120 mm
    equivalent, about 850 m away): 16-19 m tall, 0.12-0.21 of their height across, about 0.15 in
    the middle. The foot and shoulder, and the level of the widest ring, are visual
    estimates from the same photograph. The Province of Trento's LiDAR PAT 2014 / 2018
    (0.5 m, CC BY 4.0) is a cross-check on width: for 52 likely cypress tops on the rock,
    the median equivalent crown radius (from the area above 0.60 of each tree's height)
    is 0.076 of its height (median radius 1.18 m; coarse cells tend to overstate it).
    Mid detail keeps the cone's base level (0.08 of height) but takes the new width
    and five sides: five triangles instead of six. Bricks hold a tree's place, kind and height,
    not a finished crown, so the shape needs no bake.
  - *Round trees and olives (`models/trees/round/`, `models/trees/olive/`, `road_view::tree`, kinds 0 and 6).* Their models are the
    shapes the code draws, in its colours: a crown of six sides on a trunk of four (32 triangles; 16 in the lighter one, five
    sides on three). A test holds crown and trunk to the code's within 1 mm, at the heights below. One shape scaled by the
    height cannot do all the code does. The code's trunk has 5 cm in its radius whatever the height: the models have it
    as at 7.5 m and 5 m, round figures of our choice (the castle rock's trees have medians of 7.6 m and 5.3 m), so a round tree of 3 m has a trunk of
    0.11 m for 0.14 and one of 15 m has 0.55 m for 0.50. In code a round tree up to 2.5 m has no trunk, and at 2 m its crown hangs 0.39 m
    over the ground: with the model it has one. The models' trunks have no ends, which are not seen: 8 triangles
    fewer than in code near and 6 far (32 for 40, 16 for 22), but 8 and 6 more for the round trees up to 2.5 m (32 for 24, 16 for 10).
    The crowns' width was checked in the LiDAR PAT 2014 / 2018 (0.5 m, CC BY 4.0) on Arco's castle rock, by the survey's measure
    (the crown's area at 0.6 of the height, as a circle's radius over the height): 559 round trees have 0.33 (median) and the model
    0.34; 894 olives have 0.45 with their neighbours' crowns in it and 0.31 without, and the model 0.38. An olive is drawn
    to 0.902 of its recorded height and a round tree to 0.957, as in code. The join gives its own trees kinds 0 to 4 alone, so
    the olives drawn from the model are those a rule or a list gives ("Trees by area, and one by one", below).
  - *Umbrella pines (`models/trees/umbrella-pine/`, `road_view::tree`, kind 1).* The model is made as those two are, of the shape the
    code draws: a flat crown of seven sides on a trunk of four (36 triangles for the code's 44; 18 for 24 in the lighter one, six
    sides on three), held to the code's within 1 mm by the same test. The code's trunk has 6 cm in its radius whatever the height, and the model has
    it as at 12 m, a round figure of our choice among the heights the join gives this kind (over 9 m, up to 22 m): a tree of 9.1 m has a trunk of
    0.41 m for 0.42 and one of 22 m has 0.99 m for 0.94. The shape is by eye and was held against no measurement: the survey of Arco's
    castle rock does not tell pines apart. In a contributor's photograph of Arco (December 2026) a tree by the road that looks like an
    umbrella pine, species not checked, has a domed crown, much deeper for its width than the drawn one.
  - *The other six kinds (`models/trees/{orchard,citrus,broom,scrub,reeds,palm}/`, `road_view::tree`, kinds 4, 7, 9, 3, 5 and 8).* Their models are the
    shapes the code draws, by eye and held against no measurement; tests hold each to the code's within 1 mm at one height, and hold the triangles of both
    (near / lighter, code then model): orchard and citrus 40 / 22, 32 / 16; broom and scrub 18 / 6, the same; reeds 8 / 8, the same; palm 66 / 66, 56 / 56. What
    one shape scaled by the height cannot do, and what was chosen:

    | kind | exact at | elsewhere |
    |---|---|---|
    | orchard tree | 4 m | trunk of 0.105 m for 0.115 at 3 m, 0.158 for 0.153 at 4.5 m |
    | citrus | 3 m | trunk of 0.087 m for 0.092 at 2.6 m, 0.113 for 0.108 at 3.4 m |
    | broom, scrub | 1 m | the foot 0.15 of the height under the ground for 15 cm: deeper on a slope, and about 3 % narrower at the ground at 2.3 m |
    | reeds | 2 m, but for the blades' lengths | each blade's length is drawn by chance in code, 0.8 to 1 of the height; here they are 0.87, 1, 0.80 and 0.93 in every clump |
    | palm | 8 m | the code's trunk is 17 cm at any height and its fronds stop growing at 8 m: at 2.8 m the model's trunk is 6 cm, at 11 m 23 cm with fronds of 4.18 m for 3.04 |

    A bush of scrub has one of three greens by its key: the file says them (`m7_tones`) and the game picks as the code does. The game draws a face from its front
    alone, so a blade and a frond are there twice, looking either way, as in code. The trees joined from the bricks are of kinds 0 to 4: scrub and orchard trees are
    drawn from their models (11,273 and 105,737 within 1.5 km each way of Arco), and no citrus, reeds, palm or broom is yet. The clumps that dress a hillside stay in code.
  - *Vines (`join/things.rs`, `format::BAYS`).* Land of the map that grows vines has rows of pergola, bay on bay, in place of an orchard's trees. The figures are those of
    the growers' protocol of Trentino's wine sector (Protocollo d'intesa, 2009), of a region where most of the map's vineyards here are:

    | | double | single | basis |
    |---|---|---|---|
    | from row to row | 5 m | 3 m | the protocol: 4.5 to 5 m, 2.6 to 3.0 m |
    | the arms' heel | 0.90 m | 0.90 m | the protocol: 0.85 to 0.90 m; of the single one it gives none: assumed |
    | an arm | 1.75 m out, 70 % | 2.20 m long, 25 degrees: 1.99 m out | the protocol: 70 to 100 %, 1.5 m left between two rows' arms; an arm of 2.20 m. 25 degrees: 20 to 30 in the trade's descriptions |
    | its end over the ground | 2.125 m | 1.83 m | from the above |
    | from post to post, a bay's length | 5 m | 5 m | estimate |

    A field has single ones where the plane that fits its ground best rises 5 % or more, else double ones. The protocol has single ones on the hills and mostly
    double ones on the valley floor and gives no slope: 5 % is our choice. Of 2,139 vineyards measured round Arco (29 December 2026) 76 % of the land is flatter. The
    arm hangs out downhill: read out of the protocol, which has it flatter on steeper ground so that it can be reached, and not said there. That every vineyard is a
    pergola is an assumption: the map does not say how vines are trained. A bay stands where both its ends and its middle are in the field and as clear of roads,
    houses and walls as an orchard's tree. A field that a brick's edge cuts is one: its rows run by the
    longest side of all its parts, and it is judged by its ground within 50 m of the line, which both bricks have, so that they say the same of it.
    (Assumed: that no field lies in three bricks, or in two and near a third one's line, where two bricks could still differ. Of the 66 cut fields with vines on both sides
    none does in the bricks of 29 December; a sure rule would need ground that every brick has over a whole field.)

    How it is drawn (`road_view::pergola`, `leaves_view.rs`): a post, two arms or one, four stems, and leaves. The first tries were solid sheets, which looked like green
    panels, and then clumps of faces. The leaves are now a picture painted in code, as the setts' pattern is: 5 m of canopy, 1024 by 512 texels, with leaves of 11 to 19 cm in six
    greens, canes, gaps, and shoots that hang from the arms' ends. Between the leaves it is seen through (the engine's mask, no shader of ours), in the shadows too. A bay shows some
    stretch of it, some way round, on three panels an arm near and one lighter, and is up to 5 % higher or lower than its neighbours. The panels are twisted, each
    another way: seen along the arms, leaves in one plane shrink to stripes. Each goes over into its hanging shoots at a place of its own and aslant, and the shoots lean out
    to a point, so that leaves end the shadow on the ground and not one straight fold. Where the camera smooths edges the leaves' are smoothed too, or they flicker as one drives.
    No row is straight and no plant like the next: a row wanders by up to 0.42 m to either side, by the place on the ground, so that bays still meet; a post stands up to 0.2 m
    along and 6 cm across from its place and leans by up to 8 cm; near by each panel, as good as a plant, has its own length (up to 15 % more), height (7 % either way), place and
    green, lighter or darker, yellower or bluer. How much is by eye.
    No bay stands on ground steeper than 40 % along its row, or with its middle more than 25 cm off the line between its ends: a row has a gap at a bank's edge. A leaf is about twice a vine's, or none would
    be seen from a car. Somewhat under a quarter of the picture is leaf, and each of its smaller copies has as much (the smallest more), or fields would thin out with the distance. It is painted once at the
    world's start, in 15 ms. All of
    this is by eye, chosen by the contributor among seven drafts; the season is summer, the game's one. The ground is earthier than an orchard's.
    Lighter, a double bay has 10 triangles and a single one 7: for the ground they take less than an orchard's trees, 16 for 27.5 m². Near they have more, 36 and 25.
    From far the map's land has no word of what grows on it: there a vineyard is an orchard, a little greener. (An area of ours says it from far too.)

    What it costs (31 December 2026, Apple M5 Max; the set of 29 December): the brick with the most vineyards joins in 3.50 to 3.64 s for 3.43 to 3.50 s, with 105,669 double
    and 24,266 single bays and 51,614 orchard trees for 167,028 orchard trees. `low`'s heaviest views within 500 m of five places among vineyards have 24 to 7,212
    triangles fewer than before (863,000 to 1,179,000; all over the limit either way, #214). Offscreen at 1920x1080, low over the vines beside a road, the game's status lines
    say 112 to 128 frames a second on `high` for 119 to 149 with the orchards, and 279 to 353 on `low` for 273 to 338: three readings each, a rough measure.
  - *What the overrides cost (28 December 2026).* The cypress's model was the one file there was, 4 kB, so these
    are a floor to measure later stages against. Arco, bricks of format v12, `--at Arco`, 1600x900 offscreen, 600 frames, one run each
    on an Apple M5 Max (128 GB, macOS 27.2.1) with no build beside it, though other programs kept the
    load average at 8-10:

    | | `low` without | `low` with | `high` without | `high` with |
    |---|---:|---:|---:|---:|
    | a brick joined, mean of four at once [ms] | 2824 | 2882 | 2899 | 2956 |
    | the slowest of the four [ms] | 3802 | 3870 | 3892 | 3970 |
    | the world opened [s] | 4.05 | 4.11 | 4.15 | 4.22 |
    | start to picture [s] | 14.17 | 13.89 | 15.57 | 16.12 |
    | peak memory footprint [MB] | 4847 | 4801 | 8998 | 8954 |
    | largest resident size [MB] | 3638 | 3739 | 4498 | 4444 |

    The joins took 2 % longer with the file in both pairs, and the memory went either way. One run each does not tell
    2 % from chance, and joining does not read the overrides but for one checksum. The frame rate of these runs
    (259-371 a second on `low`, 136-186 on `high`) swings more within a run than between two, so it says only that both are far over 60.
    Triangles: from the heaviest view within 500 m of Arco `low` draws 1,164,160 with the model and 1,163,762 without,
    398 more; that is over `low`'s limit of 450,000 either way in this set (`low_keeps_its_budget_round_real_places`). On `high` they were not counted;
    247 cypresses stand within its 900 m of the start, 24 triangles more each, so at most 5,928 more (worked out).
    With the round tree and the olive too (6 kB each, 29 December 2026), against the cypress alone, the same view, machine and way, one run each,
    from a build with `codegen-units=16` (so not to be set beside the table above): a brick joined in 3061 ms against 3011 on `low`
    (mean of four) and 3099 against 3098 on `high`, the slowest in 4115 against 4044 and 4167 against 4135. Peak memory on
    `low` was 4705 MB against 4766. On `high` it was 8885 MB against 6693, so that pair was run three times more: 8827 to 8940 MB with them, 8335 to
    8875 without. The 6693 was a chance, and what is left is within the runs' own spread. `low` draws 1,160,304 triangles from its heaviest
    view within 500 m of Arco, 3,856 fewer than with the cypress alone, and is still over its limit.
    With the umbrella pine too (7 kB, the same day, on later code, so its counts are not to be set beside those), `low` draws 1,168,948 triangles from that view for 1,169,136
    without it, 188 fewer. The joining time and the memory were not measured again: it is one more file of the same kind.
    With all ten kinds (3 to 9 kB each, the same day), against those four: now most trees round Arco are drawn from a model, so the drawing out itself was measured
    (`world_bake::expand`). The brick with the most orchard trees there (88 chunks, 68,732 of them) takes 182.8 ms against 177.1 near and 81.9 against 83.7 at the lighter
    detail, and 181.7 and 86.3 with none from a model: the mean of three taken in turn, which lie up to 16 ms apart. It has 11,661,666 triangles against 12,211,522 near, 5,045,295 against
    5,457,687 lighter. A brick joined in 3170 ms against 3177 on `low` (mean of four) and 3334 against 3264 on `high`, the slowest in 4270 against 4292 and 4484 against 4388; peak
    memory was 4327 MB against 4295 and 8136 against 8118: one run each, nothing outside the spread seen above. All from builds in release with `codegen-units=16` for the game. `low` draws 1,168,268
    triangles from its heaviest view for 1,168,948.
  - *Trees by area, and one by one (`overrides/ours/trees.ron`, `trees` in a places' file; `m7_scene::tree_rules`, `join::things::trees`,
    `region_trees.rs`).* A rule changes a tree's kind and nothing else: the join draws every tree's place, height and chance as before and asks the
    area only for the kind, so without the files the trees are the same to the bit (a test holds those recorded before the change). A list takes the
    place of the tall trees in its outline. The growth round them is worked out with the trees the list takes away, so nothing changes outside the outline.
    Arco's castle rock is the one list so far (survey: LiDAR PAT, 0.5 m, in the castle's README). Its outline had 506 tall trees (464 round, 10 umbrella pines, 32 cypresses), and 1,486 of the
    list's 1,602 stand there now (852 olives, 545 round, 89 cypresses); the other 116 are too near a wall, a road or a house. Its 156 bushes and 42 orchard trees stay.
    Two areas of `trees.ron` take the slope on from there to the first houses, olives and on its shoulder cypresses, drawn by eye from photographs of our own: 65 trees change their kind,
    52 of them to olives, none over 6.5 m. That height is a choice, the one up to which the survey's script calls a tree an olive.
    A cypress listed at up to 27.5 m stands at 22 m, the join's limit for any tree. A rule has no say in a tree's height, but may say how high a kind grows (`to_m`): with a share alone a tree of 17 m became an olive.
    Measured there on 30 December 2026, with the list and without, one run each, from a release build with `codegen-units=16`: the castle's brick joined in 2443 ms against 2356 on `low` and
    2719 against 2484 on `high` (the mean of four bricks 2962 against 2896 and 3288 against 3019; all four took longer, by 26 to 94 ms and by 231 to 358, the castle's not the most, so one run each does not tell the list's part from chance). Peak memory was 3754 MB against 3706 and
    4256 against 4556, within the spread seen above. The chunks shown on `high` have 7,602,973 triangles against 7,571,767. `low` draws 1,179,032 triangles from its heaviest view, on the castle's
    lane, for 1,168,268: 10,764 more, over its limit of 450,000 either way. They are the 980 more trees
    of the outline (a round tree or an olive has 32 triangles near and 16 lighter, a cypress 30 and 5), of which a view has a part; they were not counted tree by tree. The street drives within 130 m of the castle are the same with and without: the lane up to it clean both ways, Via Orbia
    given up both ways after 240 s, as lanes too narrow for the test's car are.
  - *What a view leaves out (`choice`, `sight`).* After Bevy's own culling each view drops from its
    picture what the ground hides from its camera, and from its shadow maps what is hidden
    along with the ground its shadow falls on, or is farther from the camera than the rules
    let its kind cast (`casts`). Only the ground hides, read every 16 m along at least nine lines to
    the top of a brick, 2 m of clearance asked; in doubt it is seen. The ground read is the
    height grid, opened where a road runs lower through it (`sight::Openings`: tunnels,
    cuttings); a piece that touches a bore is never hidden, and nothing is from an eye in a
    tunnel or within 150 m of its mouth (assumed). A map, which looks straight down on every
    spot, asks no line of sight. An answer counts while the eye is within 4 m
    of where it was asked from, so a view that jumps shows everything at once and hides
    again as the answers come in, 10 000 heights a frame. The counts above do not use it: they err high.
  - *Scenery.* `ChunkGround::below` is how far the drawn terrain lies under the surface
    of the 2 m lattice of terrain heights at a point (0 in a 2 m piece none of whose
    vertices is lowered). Trees move down by it (`place_tree`), so they stand on the drawn
    terrain as on the lattice. Tufts and shrubs beyond a road's ground strip stand on the
    drawn terrain (`verge_ground_y`). Signs, milestones, lamps and parasols do not move: on
    a verge they stand on the verge; their posts and feet reach `below` further down.
    Shelter posts, buildings' feet and walls' feet (by the most along each) reach as far
    down; a beached boat lies lower by it, never under the sea. Hillside crowns were
    already set on the drawn surface. Shallow water is drawn from the same triangles. Skid
    marks off the road (where the tyre is on the lattice) are laid on the drawn terrain
    where it lies lower (`Streamer::mark_ground`).
  - Before, by distance alone, coarse pieces stood up to 0.9 m over the lattice on
    hillsides a car can stand on and up to 25 m on rock. Test
    `drawn_ground_is_never_over_the_physics_ground`: nothing over; at most 0.050 m under on
    full geometry and 1.5 m on `low`, borders included; no dry lattice node under the sea
    (1.46 M and 2.42 M nodes checked); vertices in road pieces dropped 0.043 m (full) and
    0.50 m (`low`) at most. Against the terrain mesh as built, on `low`: 12 337 trees as
    placed (10 646 on coarse or lowered ground) as far over it as over the lattice; every
    foot that reached under the lattice reaches under the mesh (1357 wall foot columns on
    natural ground, 660 prop foot vertices, 24 shelter posts; 20 posts with the posts
    under the footprint, on scene pack 5's bake, 8 of them on coarse or lowered ground); nothing of a prop above its
    foot moves. On full geometry also the ground under tufts beyond a road's strip. Not
    tested: hillside crowns (set on the drawn surface by construction), building feet
    beyond what the wall columns show, skid marks.
  - *Cost.* A chunk's pieces are looked up once (`ChunkGround`, which also keeps its mesh
    vertices' and lattice nodes' heights for the scenery set on them), and a piece's
    lattice heights read for its measurement go to its mesh. The memos (`LodMemo`) hold
    what the terrain alone decides and are bounded: two generations of `MEMO_GEN` pieces
    each, about 7-8 MB after a run along the route at 200 km/h (55 MB and growing
    before), the process at 617 MB at most against 670 MB (569 MB before coarse pieces
    were measured). Pieces' lattices read for their measurement, building 303 chunks
    along the route: 64 per chunk on full geometry, as before, and 79 on `low` (100
    before). A chunk has 191 k vertices on average along the route instead of 139 k (55 k
    instead of 41 k on `low`). Build times on one core of an M-series machine that other programs kept at a
    load average of 28-36, median of two runs each: 26-32 ms against 17-38 ms before
    coarse pieces were measured (`low`: 18-26 against 16-30 ms); too noisy for a closer
    figure.
- **Rendering.** Terrain in 32 m chunks at 2 / 4 / 8 / 16 m ("Terrain resolution" above)
  from the base level, lowered under the 2 m lattice where coarser, skirts against cracks
  (3 m, deeper where a coarser neighbour's edge runs more than 2.5 m off the finer
  piece's vertices: `skirt_depth`, test `resolution_borders_are_closed`; on `low` also on
  an edge whose coarser line runs more than 0.25 m over a finer neighbour's vertices), vertices under a formation pulled down,
  triangles cut away at tunnel portals; the roads as their own 1 m quads at their own
  level with painted strips 12 mm above; junction patches as 0.5 m cells cut along the
  paved edge, in the surface felt there (`SceneTerrain::surface_near_model`,
  `junction_view::pave`), cut where two surfaces meet; structures, islands, paint and scenery as separate meshes; everything cut
  into 128 m tiles for culling; a sea plane at 0 m.
- **Ground colours and hillsides (`road_view::ground_colour`, `hillside_detail`,
  `hill_cover`).** Per face (near) or vertex (far), the land cover's colour; green covers
  (grass, scrub, orchard, wood) on slopes are pulled toward a darker olive-and-scrub green
  (`HILL_GREEN`, full from about 30 % slope, none on flat ground, so the fields and the
  coastal strip by the road stay lighter); steep ground toward bare rock, high ground a
  little drier. Near terrain only: 46 m value-noise patches of dry ochre ground and darker
  scrub, and on 15-45 % slopes (where a 70 m noise picks them) terracing as vertex colour,
  a pale dry-stone band every 3.6 m of height (the share of the face's height range inside
  a band, so faces of any size show the same mean tint without aliasing; the far field
  takes the patches and that mean tint, so the near / far seam keeps its colour). Run-time
  hillside vegetation (not on `low`): a 6 m lattice, one jittered candidate per cell on
  green covers with a 12-100 % slope (kept with orchard 0.8, scrub 0.85, wood 0.45, grass
  0.45 times a slope ramp), grey-green olive crowns in loose rows (12 triangles) or dark
  scrub cushions (10), on the drawn terrain surface; none within 3 m of a formation, below
  1.5 m above the sea, within 2.5 m of a building, 3.5 m of a minor road or the railway,
  or under a deck. They go into the tree layer (no extra draws). Beach (`Sand`) is
  grey-beige pebble, `Rock` cover and the rock masses (islets, breakwater boulders) dark
  grey.
- **Closed buildings and walls in the ground (`scenery_view::building_mesh`,
  `wall_bottom`).** A house's foundation skirt reaches `SKIRT_DEPTH` = 0.6 m under the
  lowest ground along its walls (sampled every metre at run time; the baked foot, from the
  footprint's cells, lay up to 0.4 m above it on steep slopes, and the skirt went only
  0.3 m under the foot: a slot under the downhill wall). A wall's faces go 0.3 m under its
  foot or under the lowest level beside either face along each segment (ground, formation
  or deck, sampled every metre), at most 1.5 m deeper than the foot (on uneven ground the
  faces had ended over the ground between the baked points: 30 k of 108 k sampled wall
  points stood over the ground beside them). The end faces also go 0.3 m under the
  lowest level 0.3 m past the end (`end_ground`: a wall ending at a drop left a slot under
  its end). Behind every wall that holds ground (retaining, railway abutment and terrace
  walls, on every geometry setting) an earth strip runs from the wall's top at its back face to the
  ground `BACKFILL` = 2.4 m behind, 5 cm under it (`m7_scene::backfill`, drawn by
  `wall_backfill`, felt by the physics: see *The earth behind walls is felt* below): where the
  wall stands over the ground behind (about 10 k points of 369 walls more than 0.6 m)
  the retained earth now reaches the coping instead of leaving a slot showing the wall's
  back or nothing; where the ground bends away under the strip's straight outer edge by
  more than 0.1 m it is drawn in 1.5 m pieces, its edge on the
  lowest ground within 0.3 m; a segment holding no ground (sampled every metre) gets none. The strip never crosses paving: every 0.5 m along the wall it reaches only as far back
  as no road or junction formation, deck, building or kerb wall lies under it (`Paving`,
  walked out in 0.1 m steps, eroded by its neighbours), so it ends at the paving's edge;
  where under `MIN_ROOM` = 0.3 m is free it is not drawn (the paving meets the wall's
  back face). The coping has an underside (seen from below past a wall standing over a
  street). Test `walls_stand_in_the_ground` also asserts no strip vertex lies over
  paving. Free walls, parapets and headwalls hold no ground and are closed solids
  (both faces, coping, end faces). Tests `buildings_are_closed` (rays from inside every
  roofed building, tower and rock, full and `low` geometry, in 41 directions all meet the
  mesh and the face met first faces outward, counted only if two origins 1-2 cm away
  agree: a ray grazing a corner slips between faces numerically; the skirt 0.5 m under
  the ground) and `walls_stand_in_the_ground` (the faces 0.3 m into the ground beside
  them; wherever a wall holds ground, the earth 2 m behind 0.5 m or more over its open
  side, the drawn earth meets the back of its top within 5 cm and does not stand more
  than 0.15 m over the ground at the strip's outer edge).
- **Behind a wall of the map the ground is the measured ground (`format::Behind`).** The terrain's nodes are
  2 m apart, so it cannot stand upright at a wall: where the map's wall holds the ground over a road, the join
  cuts the nodes before it, and those up to one cell behind it, down to the road (`join::held::Beside::before`,
  `join::things::walls`). The earth behind the wall was laid on that cut ground and lay in a trench with it. Now
  the wall keeps how much was cut at each node, and its earth follows the ground as measured: from the wall's
  top to a cell's diagonal (2.83 m) from its middle, and in two rows more to twice that, where no cut node is
  joined with any more. It stops at paving like any other, but is laid over a road's verge that reaches past the
  wall, if a free place lies within 0.5 m of the wall's back face, and runs on under a house, whose walls
  hide it. Known: where the bank of the road reaches past the wall a dip is left 2.5 to 3 m behind it (on 28 December 2026
  the deepest of 108 over 0.6 m in 17.4 km of wall is 3.98 m). Where two walls stand one behind the
  other, the ground before the second is cut to the terrace between them, not to the road, and the earth behind
  the first lies no higher than that terrace there. Within a cell of a wall's end, where no other wall touches
  it, nothing behind it is cut: past the end no earth of a wall would hide it. A closed wall has no end. A wall for which nothing was cut has its earth as before. Tests:
  `the_ground_behind_a_wall_is_the_measured_ground`, `the_ground_between_two_walls_is_the_terrace`,
  `the_ground_at_a_walls_end_is_the_measured_ground`,
  `the_ground_within_a_wall_that_bends_back_is_the_measured_ground`,
  `no_trench_behind_a_wall_of_the_map` (reads baked bricks).
- **A house behind a wall of the map stands on the ground the wall holds (`join::seat`).** Which walls stand is said
  first, on the ground as measured (`join::things::standing`). A road past one of them does not seat a house, the ground
  behind the wall is not dug to it, and a house between two roads is dug to each road's level only where no wall
  stands before that road. When all is cut, every house's walls go down to the lowest ground along them
  (`seat::found`). Known: a house between two roads one high over the other, whose wall ends beside it, is still
  dug to the lower one on both sides. Test: `a_house_behind_a_wall_stands_on_the_ground_it_holds`.
- **The earth behind walls is felt (`m7_scene::backfill`, `SceneTerrain::level_height`).**
  The strip above is one definition in the scene crate: made once when the scene loads,
  against the ground without it (`level_height_bare`), drawn from it
  (`Backfill::surface`, the same triangles split the same way) and felt by the physics:
  where the level a point picks is the ground, the ground is the higher of the two. The
  wall's top band between its faces is felt too (`Backfill::top`, where the segment has
  a strip); the coping, 8 cm higher and 5 cm wider, is not (a cap, not ground). A point
  in the earth is in it, not in a tunnel bored under the hill beneath (the strip is
  applied after the level pick, not before it). Roads, junctions, paint, shelter posts
  and the bridge decks' level stay on the ground without the strip (`height_at_bare`),
  as drawn before. Before, the strip stood up to 4.5 m over the ground the tyres felt
  (the wall's foot pulled the terrain down; the note at Cefalù: a car sank through the
  drawn earth beside a wall and rolled down the hill under it). The low preset now draws
  every strip, like the others (the physics is the same on every preset): its worst view
  on the route rose from 345.5 k to 349.4 k triangles (limit 360 k, target 300 k; over the
  target at the same 3 km as before). Index (until stage 2 of *drawn is felt*, which put
  the earth in the ground set, felt by this same rule: *The earth behind walls in the
  set* below): the 118 764 felt triangles on 8 m blocks of 2 m cells, 19.2 MB (18.3 MiB,
  as this entry first gave it), built in
  about 0.2 s at load; a height query costs the same away
  from walls and about 39 ns more over the strips (cache-cold random points: 102 to
  141 ns), with an 8 m cell it was about 95 ns. Along the route the physics steps 7-8 %
  slower than before in the village throughput test (Via Nazario Sauro 17 443 / 17 268
  steps a second against 19 063 / 18 612, Castello 15 014 / 14 739 against 16 171 /
  16 122, Via Messina 9 128 / 9 458 against 9 836 / 10 126; two runs each, the test alone
  on a loaded machine). Memory at Cefalù: the index 19.2 MB (triangles in f64 and the
  grid) and the walls' strips, kept for the drawing, 6.0 MB more (`FillIndex::stats`).
  Triangles stored in f32 relative to their block would about halve the index; not done.
  Load time and memory in the web build are not measured.
  Tests: `drawn_ground_is_never_over_the_physics_ground` checks every upward triangle of
  the strips in its chunks (centroid and corners) against the felt ground on full and low
  (at most 4.4 mm over: f32 vertices); the survey of the time (since replaced by
  `drawn_against_felt_survey`) reported how much of every kind of drawn surface stood
  over the felt ground along the route (earth behind walls: 39 411 of 107 578 points more
  than 2 cm over before, worst 4.52 m; none after).
- **The scene's figures in the *drawn is felt* entries below** are those the tests print
  on tusa-cefalu of scene pack 3 (sha256 3ce18890..., `packaging/scenes.txt`); where pack 3
  moved one, pack 2's follows in brackets. Pack 3's tusa-cefalu is the same map baked
  again with the ground read from the terrain mesh's triangles (pack 2 read the 2 m grid
  bilinearly; the grid itself is pack 2's to the bit below 605 m): its railway, roads,
  scenery and the walls' plans are pack 2's to the bit, while the walls' feet and tops,
  the walls and kerbs the baker makes from the ground (retaining walls, the kerbed
  pavements' runs) and the paved junction patches follow the new ground, by up to 2.9 m
  (a wall's foot) where the two readings of the ground differ most. The costs
  (instructions, memory, times, the coarse map's cells) and the counts quoted beside
  them are as measured at the time, on pack 2. Scene pack 3's other scene, busa (the
  lake shore round Riva and Arco), has no railway and no rail deck, so no bed, platform
  or deck; it has 28 kerbed pavements (694 points) and the earth behind 9 165 walls
  (851 771 triangles, 386 616 of them walls' tops; main's own code gives the same
  triangles, the same bits). The ground set
  there is 887 291 triangles in 637 chunks, 176.1 MB with every chunk built.
  - *Busa's memory: this stage's largest cost.* Main d330a8c built no chunk of a set on
    busa (no railway, so no bed; the earth had its own index, counted inside main's
    figure below). Here, with every chunk built, the process's peak footprint is
    668.1 MB against main's 552.5 MB (+116 MB, `/usr/bin/time -l`). Loaded with no chunk
    built it is 570.3 MB against main's 552.5 MB (+17.9 MB; tusa-cefalu 505.0 against
    497.6, +7.4 MB). The game builds a chunk only on first touch near the car, so in play
    the cost lies between those two figures; how far it climbs over a drive is not
    measured (the game does not report the set's built size, and no autodriven run
    counted it).
- **The railway's bed is felt (`m7_scene::ground`, stage 1 of *drawn is felt*).** The
  bed is made once as triangles, per 256 m chunk, from the scene's track lines: the
  ballast (top +0.45 m over the formation within 1.5 m of the centre line, shoulders down
  to -0.30 m at 2.6 m), the sleepers (top +0.49 m, 2.6 m by 0.26 m, every 0.6 m of line,
  counted along the whole line so that they do not restart at a segment; they follow the
  line's grade), the rails (heads 8 cm wide, top +0.60 m, the baker's rail top, their
  inner faces the standard gauge's 1.435 m apart), the bank's sides (the old skirts'
  rule, above) and closed line ends. The ballast's, the sleepers' and the heads' figures
  are the old picture's, kept (flagged: no basis of their own); the old picture had the
  rails 1 cm higher and 3.75 cm further in (inner faces 1.36 m apart). A face that
  stands up (a rail's or a sleeper's side, a line's end, the bank's side) is a ramp 1 cm
  wide in plan, so the felt height is continuous; bends are mitred. No two lines meet end
  to end in the scene (the nearest ends of different lines are 9.8 m apart), so no joint
  leaves a slot between two end ramps. A chunk holds every triangle of the segments that
  reach it, in 1 m cells in 8 x 8 blocks, and is built the first time anything asks for
  it (the picture's workers, or a wheel in a cell the bed may lie in): the same bits
  whichever thread asks first and whatever the road roughness setting is then (it is
  built from the model without the roughness: the few terrain functions it asks,
  `ground_at_with` and `crossing_road_with`, take the roughness scale as an argument,
  0 here, and pass it down to where the roughness is added; tests: built in any order
  and from two threads, with the roughness off and on, both sides of a chunk border).
  The picture draws each triangle once, in the chunk its segment starts in
  (`road_view::ground_set`; ballast, banks and rails on layer 2, the sleepers on layer
  6); `low` leaves out the bank's sides and the sleepers' steep sides.
  - *Felt.* The wheels' level (`SceneTerrain::level_height`, and `surface_near` for
    their grip) is the higher of the model's level and the set's highest ground at or
    under the asking height + 0.6 m (`LEVEL_MARGIN`): a car on a rail bridge rides on its
    bed, a car on the road under it does not feel the bed 6 m over it. Not only where
    the level picked is the ground, as first planned: a level crossing west of the route
    lies on a road culvert's deck. Every part grips like ballast (`Cover::Ballast`):
    rail steel and concrete sleepers are not given a grip of their own (assumed; a
    rail's head is 8 cm of a tyre's width, a sleeper 26 cm of its length).
  - *Seen from above.* What is placed or drawn by plan stays on the model, as before the
    bed was felt: `height_at`, `surface` and the trait's `height` and `mu_scale` leave
    the set out (the car's physics does not ask them; the knocked cones do, through
    `height`, and so still sink into the bed as before: open; test `plan_view_is_the_models`: the same bits as
    without the set on a 2 m raster over every chunk the track reaches, and the road's
    own surface under every rail bridge over a road), and so do the road meshes'
    asphalt-or-verge choice (`surface_near_model`). The baker samples the terrain
    without the set (`without_ground_set`), so a rebake places what it derives from the
    ground as before.
  - *Level crossings.* The rails are flush with the road, as the baker lays it: every
    corner of the bed on the crossing road's asphalt or within 0.2 m of its edge is
    held at or under the road, and what is then wholly at or under it is left out, so
    on the asphalt the road alone is felt (measured: 0 m over it at every point checked
    on the three crossings). Near a crossing the bed is cut every 0.1 m along and across
    (`XING_PIECE`, a choice) so that it rises from the road to its own height within
    0.2 m of the asphalt's edge. The rails' heads and the dark flangeways inside them
    across the asphalt are drawn as the road's paint is, 12 mm over the road as drawn
    (`PAINT_LIFT`), and not felt. Along the crossing roads' lanes and 1.5 m either side
    the felt height changes by at most 2.4 mm per 5 cm (test
    `level_crossings_are_continuous`, held under 1 cm, the route's own bound); just off
    the asphalt, where the road's crossfall leaves the verge under the rails' tops, a
    wheel meets the bed rising in one 1 cm ramp by up to 0.21 m. `xing_clip` stays: the
    model's ground beside a crossing is still held under the rails.
  - *Limits, measured (tests print them).* The bank's sides are ramps 1 cm wide, felt
    from beside only up to `LEVEL_MARGIN` over the wheel: of 43 294 points along the
    bank (every 1 m, both sides), 39 834 (39 842) have the shoulders' foot at or under
    the ground beside it, 2 499 (2 527) stand 0-0.6 m over it, and 961 (2.2 %; 925, 2.1 %)
    stand over 0.6 m (up to 4.25 m on both packs, at (-4626.6, 61.0)): from the ground
    beside those a car runs into the drawn embankment instead of onto it (`bank_sides_over_the_ground`). Outside the crossings the bed lies on
    roads in 28 places, 453 m2 on their paving and 563 m2 (564) on their verges, where the
    grip is the ballast's: on the coast road around km 9.1, km 11.65-12.25 (the track
    right beside the road), km 13.6, km 28.5-29.1, and on Via Arconide in Castel di
    Tusa (`bed_on_the_roads`). Still on the model only: the station platforms (drawn
    0.6 m over the felt bed beside the track), the rail bridges' and viaducts' own
    surfaces, the overhead line (drawn only). `drawn_against_felt_survey` (ignored)
    measures the rest.
  - *Lookup.* Before any chunk, a coarse map made from the segments alone says where
    the bed may lie: the 1 m cells whose centre is within 3 m (the bed's reach from its
    segment) plus half a cell's diagonal and 5 cm of a segment, 150 410 cells, 2.4 % of
    the chunks the track reaches; kept as one bit per 8 m block over those chunks and a
    64-bit mask of cells for each of the 4 732 marked blocks. A lookup outside a marked
    cell (along every road, all but 474 of the 130 914 points asked at by `lookup_bench`, a
    measuring program since removed)
    reads a bit or two of it and nothing of the chunks, and builds none. Tests
    `every_segment_in_every_chunk_it_reaches` (every corner of every triangle within the bed's reach of its segment and in a
    marked cell) and `the_coarse_map_changes_nothing` (446 million lookups on a 0.25 m
    raster over every chunk, the blocks' borders and points 1e-9 m either side of them,
    under four heights: the same bits with and without the map).
  - *Cost.* Counted in instructions retired (which do not depend on the machine's
    load; `/usr/bin/time -l`, a run of 101 passes less a run of one), a height lookup
    at a point with no bed near takes about 1 261 instructions, against 1 225 before
    the set (2.9 % more; 1 285 against 1 247 at points in a chunk that holds bed but
    off its cells). Of the 36: about 18 are the coarse map's test and taking the
    higher of the two levels (1 261 against 1 243 with an empty set); 8 to 15 are the
    same test and comparison with an empty set (`level_height` calling the set at
    all); 2 to 4 pass the roughness scale down as an argument (the price of building
    the bed without the roughness; a thread-local flag read on every lookup cost 12);
    about 4 are not tied to any one line (how the compiler inlines and lays out the
    longer path). The village throughput test runs 3.5 % more instructions (1.269e11
    against 1.226e11), 3.1 % of them the felt level's test and the scale argument
    (1.231e11 without them). In time, on a busy machine, the lookup bench gives about
    71 ns with the set, 69 without and 68 before the set, and the village test's
    streets step as fast as before within the noise (Via Messina 8 175 to 8 743 steps a
    second with the set, 8 465 to 8 543 without, under the ignored village set).
    Heights and surfaces of the model alone are bit-identical to before the set at
    the road roughness 0, 0.5, 1 and 2 (the bench's points and a 0.5 m raster over 40 m
    either side of every road: 15.2 million points, among them a million in junction
    patches and 150 000 on bridges' and tunnels' spans; `ground_at`, `level_height`
    at six heights, `surface_near` and `surface`).
  - *Size.* 602 827 triangles in the 97 chunks the track reaches, 92.4 MB when all are
    built (about 0.95 MB a chunk: a triangle is 80 bytes, its corners as f64, plus the
    cells' lists); building all of them takes about 20 ms on one core. Corners as f32
    (40 bytes a triangle) would about halve it; not done.
  - *Tests.* `crates/m7-scene/tests/ground.rs` (the bed felt along every line at the
    centre and on both rails, the roads felt as before, the level crossings, a roadster
    set on the track settles on four wheels on the bed and drives 30 m) and
    `drawn_railway_is_felt` (every drawn bed triangle in the set's chunks, full and
    `low`: none over the felt level at its centroid).
- **Kerbed pavements are felt (`ground::kerb_segment`, stage 2 of *drawn is felt*; until 28 December 2026, no brick has such slabs since).** The
  slabs of the 24 kerbed pavements beside the coast road and the village roads
  (`wall::KERB`, 1 325 points (1 326: the baker decides a kerb's run on the ground, and on
  the new ground one ends a point sooner) 2 m apart, 1.6 m wide, their tops 0.14 m over the
  asphalt's edge as baked) are triangles of the same set, built per chunk on first use
  and felt by the same rule; the picture draws those triangles from the same chunk
  (`road_view::ground_set`, coloured by the face the set records, `Part::Kerb`:
  kerbstones 0.15 m wide along both edges, paving between, the ramps; the paving shaded
  per 2 m segment by the key of the old picture, its segment and the kerb's first point,
  so the colours are main's: the chunk records which kerb segment each run of its
  triangles is of, `GroundChunk::kerb_source`). Before, the slab was drawn only and a
  wheel on it sank to the model's pavement under it.
  - *Shape.* The top is the record's (linear along each segment; the paving's quad is
    split about its middle so that on a bend its top stays within 0.2 mm of that,
    measured, where two triangles left up to 1 mm). Both sides are ramps 1 cm wide
    (`FACE`) inside the slab, down to a foot by the bank's rule of stage 1: 0.5 m under
    the lowest of the model's ground (roughness 0) at the foot and 3.5 m out, at least
    0.6 m under the top. (Found while building: the baked foot stood up to 0.17 m over
    today's ground at 55 of 2 604 cross lines.) The pavement's ends have their ramp 1 cm
    beyond the end.
  - *Never on asphalt.* Where the slab would lie on a road's asphalt more than
    `KERB_SEAT` (1 cm, the face's own width) inside its edge, at a level within
    `LEVEL_MARGIN` of the slab's top, that part is left out, cut at the asphalt's edge
    (found by halving to 5 um), its 1 cm ramp inside what remains and the kerbstone
    along the cut. The baker lays the slab's road-side edge on the asphalt's edge at
    points 2 m apart, so on a bend the straight edge between them runs over the asphalt
    by the chord's sagitta, up to 3 cm here: those slivers are cut too. The rule cuts 10
    runs of kerb (test `where_kerbs_are_cut` lists them): 0.1 to 8 m along each of
    eight bends by a few millimetres to 2 cm (under 0.05 m2 each), and on the hairpin of
    Via Dante Alighieri one kerb over 17 m (2.0 m2) and the other's loop. That kerb's
    line loops there (an offset line on the inside of a bend tighter than its
    width); three segments whose slab would be inside out (`kerb_folds`: not a convex
    quadrilateral) are left out whole, their neighbours ending in a 1 cm ramp. The fold
    the picture showed over the road there is gone; the inner kerb now ends with a short
    gap at the corner.
  - *Measured (tests print them).* `a_kerbs_top_is_felt`: 37 090 (37 117) points on the
    tops, every one within 0.17 mm of the slab's top; at 7 764 (7 773) the model's own ground stands
    over it and is felt (the model's pavement rising behind the kerb). `the_asphalt_
    beside_a_kerb_is_mains`: of 10 408 (10 416) points 5 cm inside the asphalt's edge along the
    kerbs' roads, every one is felt as with the model alone, bar 25 on the inside of the
    hairpin that the model itself puts beside another stretch of the road, on its
    pavement (6 of them under the inner kerb's slab; the test holds them to 25, within
    12 m of the hairpin). At the edge itself 312 differ, 2
    cm inside 10. `no_step_onto_a_kerb`: the felt height across every kerb has no jump
    (2 602 (2 604) lines, sampled every 1 mm, then 10 um); 5 steps of the model's own on the
    hairpin remain where the model alone steps too (held to 5, there). 31 of the 2 602 outer sides stand
    more than 0.6 m over the ground beyond them (up to 0.64 m): from there a wheel does
    not climb them, as at the bank's sides. `no_kerb_stands_on_a_structure`: no kerb
    lies on a deck (the feet read the ground, which knows no decks): at 37 191 (37 218) points
    the level under the slab is the ground's; the tallest side is 2.86 m, where the
    ground falls away within 3.5 m of a pavement. `drawn_kerbs_are_the_sets`: the 29 108
    (29 120) kerb triangles are in their chunks' meshes, the same corners, once each. In
    `drawn_against_felt_survey` the kerbs' tops row has 14 981 (14 993) of its 15 410
    (15 422) drawn points within 2 cm of the felt level (604 of 15 612 before the kerbs
    were felt, on pack 2; 13 177 were drawn 10-50 cm over it); 428 are drawn under it
    (the model's ground over the slab), and one 0.49 m (0.51 m) over it at (-9899.3,
    -1610.2): the coping of a retaining wall 0.4 m thick whose line runs 0.2 m inside the
    pavement (examined: the drawn triangle is the wall's top, 8 cm over its 48.12 m
    (48.13 m: the wall's top follows the ground); the kerb's top, felt, is 47.68 m). A wall, not ground: a wheel
    on the pavement there meets the wall's face (drawn, not solid: the owner keeps solids pass-through for now).
  - *Cost (pack 2, as measured then).* 29 120 kerb triangles on pack 2 (29 108 on pack 3,
    `drawn_kerbs_are_the_sets` above); with them the set is 672 723 triangles in 104 chunks,
    95.8 MB when all are built (92.4 MB in 97 without). The coarse map is marked from
    each segment's outline (the convex hull of its corners and end ramps, no terrain:
    the cut only takes away): 157 893 cells (150 410 without). A lookup away from every
    part costs what it did (1 330 instructions both, the same bits); the bench's
    lookups 1 333 both. The cells along a kerb's road-side edge hold carriageway too:
    of 1 267 941 carriageway points of the non-street roads (every 0.25 m across),
    18 934 now pass the map (11 427 before) and cost about 1 841 instructions there
    against 1 650. The ride test's five paths (four away from kerbs, bit-identical to
    before; one with a wheel along a kerb) cost 2.8 % more instructions a step in all:
    the four away from kerbs within 0.1 % of before (the run-to-run spread), the one
    along a kerb 12.7 % more (2.79 against 2.47 million instructions a step).
    *Loading:* the kerbs of a chunk are built once, with the set's chunk, and drawn from
    it: 28 ms for the 17 chunks with kerbs, at most 8.9 ms for one (chunk (8, 0),
    with the hairpin of Via Dante Alighieri; one core, a loaded machine). Before, the picture
    built every kerb whose box reached a chunk again, whole: up to 14 ms more for that
    chunk.
- **Station platforms are felt (`ground::Platform`, stage 2 of *drawn is felt*).** The four
  platforms (one per station building with a track within 40 m) are slabs of the same set,
  made by the kerbs' code (`slab_segment` on a `SlabLine`: a line, its normals, the slab's
  span across, its top), drawn from the set's chunk (`road_view::ground_set`, layer 2) and
  felt by the same rule. Their figures are the old picture's (`structures_view::station`,
  kept, flagged: no basis of their own): from 1.75 to 4.75 m off the track's centre line
  on the building's side, the top 0.9 m over the formation, 75 m either side of the track's
  point nearest the building, a pale strip 0.3 m wide along the track-side edge.
  - *Shape.* The track-side face, the back and the ends are ramps 1 cm wide inside the
    slab down to a foot by the bank's rule (before, the picture drew the track-side face
    only, from 0.2 m up, and left the back and the ends open). The platform covers its own
    track's shoulder (the higher part is felt: `the_bed_beside_a_platform_is_unchanged`,
    436 089 lookups off the platform, the bed's own bits). Surface: the pavement's
    (assumed, flagged).
  - *Another track's bed.* No platform lies over another track's bed: where one would (within
    2.6 m, the shoulders' foot, of another line's centre line, its formation within 2 m of
    the platform's: assumed, the tracks at a station run at one level), that part is cut
    as a kerb is at the asphalt. It happens once: at the western end of the platform at
    (3348 to 3380, 251), where a second track runs in beside it, along 16 segments, 21.4 m2
    left out; the nearest corner to another track's centre line is then 2.5999 m. A line
    that continues the platform's own track end to end (an end within 1 mm of one of its
    ends, running on in its direction within 8 degrees) is that track, not another, and
    does not cut it (`a_track_continuing_end_to_end_is_the_platforms_own`, on hand-made
    lines; none meets a platform's track so on the scene, and `a_platforms_top_is_felt`
    holds that count at 0, so that the rule cannot hide a real second track).
  - *Roads.* No platform lies on a road: at 272 084 points on the platforms' triangles no
    road's asphalt and no level crossing's road is within 0.6 m of the platform's height
    (`no_platform_on_a_road_or_a_crossing`; the nearest crossing is 4.2 km away), so a
    platform needs neither the kerbs' cut at the asphalt nor the bed's at a crossing.
  - *Measured.* `a_platforms_top_is_felt`: 7 891 points within 0.01 mm of the top, 146
    left out by the cut. `a_scheggia_settles_on_a_platform`: on each platform, four wheels
    on its top within 1 cm. `no_platform_stands_on_a_structure`: under 7 104 points the
    model's level is its ground; the tallest face is 4.20 m (4.25 m) (at (10854.0, 1392.3), where
    the ground falls away within 3.5 m). In `drawn_against_felt_survey` the platforms'
    row has 3 083 of its 3 151 points within 2 cm of the felt level (none of 3 169
    before, 2 967 drawn over 50 cm over it); 68 are over 50 cm, where something drawn
    stands over the platform (the worst, +7.4 m, the same as before). Examined point by
    point: 6 are the cross beams of the station's portal gantries (7.2 m over the
    formation, at (10448.2, 1426.3), (10555.2, 1411.5) and (10836.2, 1384.3)); 62 are the
    balcony slabs of two seafront houses beside the platform at Cefalù (`building_details`,
    2.85 m over the house's floor: 1.85 to 1.9 m over the platform's top at (10494-10513,
    1427-1430), 3.3 m over the ground at (10578, 1422)). None is ground a wheel can reach:
    a car on the platform passes under the balconies (drawn only).
  - *Cost.* 9 792 triangles (682 515 in the set, 97.3 MB when all are built, 95.8 before);
    the coarse map marks 158 820 cells (157 893). The bench's points passing the map and
    the carriageway points passing it are unchanged (474; 1 231 and 18 934), a lookup away
    from every part costs what it did (1 331 or 1 332 instructions against main's 1 330
    or 1 331, the run's own spread; the same bits), and the five ride paths are bit for
    bit as before. Building the platforms takes 17.6 ms on one core, at most 9.0 ms in
    one chunk (the cut one: its cut's edges are found by halving).
- **Rail bridge decks' tops are felt (`ground::deck_tris`, stage 2 of *drawn is felt*).**
  The 16 railway decks (4 plate girder, 9 masonry arch, 3 street decks; no road viaduct of
  the scenery lies within 10 m of the track, so none carries one: the nearest is 317 m
  away, `no_track_on_a_viaduct`) have their top between
  the parapets (0.35 m in from each edge, the picture's parapet, kept) in the set, flat
  across at the formation level, two triangles per point of the deck's line, laid as the
  picture laid them (`DeckFrame::edge`, a skewed deck's ends along its abutments), drawn
  from the set's chunk (the structures' layer, the old shade's middle: its 5 % per-bridge
  jitter is not kept) and felt by the set's rule; surface the paved cover's (assumed,
  flagged). Before, the top was drawn only, and a wheel beyond the bed's shoulders fell
  through it to the road or valley below.
  - *Where it is felt.* Beside the bed: the shoulders fall from the ballast's top to 0.30 m
    under the formation at 2.6 m from the centre line, so they pass under the deck's top at
    2.16 m (the picture drew the deck over them there too); from there to the parapets the
    deck is felt: a strip 0.49 m wide on the 6 m decks (half width 3.0 m; 12 of 16), 9 cm
    on the two 5.2 m girder decks, and on the street deck of two tracks (13.0 m) and the
    9.2 m arch the top between and beside the beds (widths between the decks' outer edges,
    the parapets 0.35 m in from each). This is the one place the bed is felt differently: in
    `drawn_railway_is_felt`, 577 m2 of the shoulders' drawn faces (on the decks) now lie
    under the set's top, the deck's (93 615 m2 felt within 1 mm, 94 192 before). In
    `drawn_against_felt_survey` the decks' row has 1 861 of its 3 200 points within 2 cm
    of the felt level (94 before); 1 330 stand over 50 cm over it. Examined point by point
    (by the drawn height against the deck's record): 1 263 are the parapets' tops, 0.8 m
    over the deck (in the parapets' 0.35 m band or just outside the deck's edge, under
    their coping; the worst, +9.6 m at (11732.2, 1258.3), is the arch's parapet, 9.6 m
    over the ground under it); 61 are faces 1.2 to 1.3 m under the deck's top just outside its
    edge (the deck's underside level: the tops of the arch's and the girders' supports);
    6 lie beyond any deck's record by more than 0.5 m. None is the deck's top between the
    parapets: a wheel reaches them only through a parapet (drawn, not solid: the owner keeps solids pass-through for now).
    `a_decks_top_is_felt`: 21 949 points within 0.01 mm of the drawn top, 135 where the
    model's own level stands over it (the decks' ends in the ground), 631 under the second
    track's bed; over the shoulder the drawn top (two flat triangles per segment) stands at
    most 5.21 mm off the line's level on a curved deck, measured, held to 6 mm (and to at
    least 1 mm, which shows the test reaches a curved deck).
  - *Never from below.* No ramp goes down from a deck's sides; like the rest of the set it
    is felt from at most 0.6 m under it. `a_deck_is_never_felt_from_below`: at 12 938 points
    under the decks (1 071 on a road) the level felt is the set's without the decks, the
    same bits; 489 points where the deck's top is within 0.6 m of the ground under it (its
    ends, and the street deck whose formation stands 4 to 50 cm over the ground at its
    ends) are where a wheel meets the deck's end as a step, as at any slab of the set.
  - *Off a deck's end: the fills (`ground::deck_end_tris`, `Part::DeckEnd`).* A deck's top
    ends square to its line (along the abutment on a skewed deck). Before, past the end the
    bed's shoulder went on under the deck's top, so a wheel between 2.16 and 2.6 m from the
    centre line stepped down up to 0.30 m (at (-6929.5, -234.6)); beyond 2.6 m it left the
    deck over the bank's side and dropped to the ground beside the embankment, up to 4.63 m
    (at (-12628.0, -1244.5)), 3.78 m on the street decks whose line lies up to 1.2 m off the
    track's (at (10109.8, 1365.4)); and on the four skewed decks the bank's side started 5
    cm past the deck's square end, leaving a gap up to 2.97 m long past the drawn end at the
    corner farther back (at (-6953.7, -248.4)). Closing these drops as ground had been left
    to stage 3, not decided; the owner's plan for stage 3 (2026-12-19) settled the deck ends
    as wanted, and this is that step. Now behind each of the 32 ends a fill closes these as
    ground of the set (felt and drawn): its top, two triangles, starts at the deck's end
    edge at the deck's level (the deck's own corners, the same bits) and falls straight out
    along the deck's end segment to a back edge square to it, `DECK_FILL` = 2.2 m past the
    deck's farther end corner (chosen, flagged, with no published or drawn figure behind it:
    the length over which the fall to the shoulders' foot is about 14 %, a slope a wheel
    rolls down; the drawn abutment block lies under the deck, 0.2 m outside the end face to
    2.2 m inward, and is not its basis; on a skewed deck the fill is up to 8.1 m long at the
    corner farther back), 1 cm under the shoulders' foot (the deck's last point's level
    carried on its end segment's grade; chosen as `SINK`, so the shoulder stands over it
    there; measured, the back edge lies at least 9.9 mm under the track's own shoulders'
    foot, at (10335.8, 1443.8), so the deck's end grade carried on misses the track's by
    under 0.1 mm there). The fall, 0.31 m over 2.2 m, is 14 %. On a skewed deck the top's
    two triangles are two planes with a crease (the end edge skewed, the back edge square):
    up to about 15 % across in one of them on the 8.1 m fill, nowhere over the formation.
    Across it spans the deck's top, parapet to parapet: under the ballast it is buried, over
    the shoulder it is felt until the shoulder rises over it, so a wheel leaving the deck
    over the shoulder rolls down onto the shoulder. Its two sides and its back fall to the
    ground by the bank's rule (`FACE` out, `BANK_UNDER` under the lowest ground at the
    corner and 3.5 m out), drawn as the bank's sides (not on `low`); its top in the
    ballast's colour, the ballast's grip (assumed, flagged). No fill lies on a road's
    asphalt, a level crossing, another deck, a kerb or a platform, and none is within 30 m
    of a tunnel portal (the nearest 63.9 m off), so none is cut and the street decks' ends
    are filled like the others (`no_deck_fill_on_a_road_or_a_structure`, every 0.1 m over
    every fill). A minor road's drawn strip passes under one fill's corner by 4 cm in plan
    (at (11766.2, 1253.6), deck end (11765.1, 1249.2), the strip on the ground some 4 m
    under the fill): drawn only, at the foot of the fill's side, not felt.
    `the_step_off_a_decks_end`, rolling a wheel every 1 cm from the end to 1 m past the back
    edge: off the end at most 8 mm (the fill's own fall over 5 cm; bands 1 cm, the old ones
    0.31, 4.65, 3.80 and 0.05 m), on the fill at most 6 mm in 2 cm (falls off a sleeper's or
    rail's side, the bed's own 4 cm, not counted), at its back edge over the shoulder 6 mm;
    the gap at a skewed deck's corner farther back 1 cm (the first sample). *Open limit:*
    beyond the shoulders' foot a wheel still leaves the embankment, now off the fill's back
    edge or side (lower by about 0.31 m than off the deck's end): at most 2.37 m on the
    decks on the track's line (the 4 cm strip of a 6 m deck beyond the foot, at (10026.4,
    1275.8)) and 2.86 m on the street decks, in the band of the deck's line that lies beyond
    the track's own shoulders (at (10112.5, 1368.3)). The fill is no wider than the deck, so
    it adds no cliff wider than the deck's end made before. The abutments stay drawn, not
    felt (the owner keeps solids pass-through for now). *Cost:* 256 triangles (2 per top, 2
    per side; 96 sides), after every deck segment in each chunk's order, so every other
    triangle keeps its place but the earth behind walls in the chunks of a deck end, which
    comes after them.
  - *The set's other triangles unchanged.* Every chunk's other triangles (bed, kerbs, platforms) are the same
    bits, in the same order, as before the decks (682 515, one hash); `roads_feel_as_before`
    and `plan_view_is_the_models` pass as they did.
  - *Cost.* 488 triangles (602 counted in every chunk they reach; 683 117 in the set,
    97.3 MB when all are built); the coarse map marks 158 850 cells (158 820). A deck over
    a road marks the road's cells under it: of the bench's points 479 pass the map (474),
    of the street carriageway points 1 247 (1 231), the other roads' 18 934 (the same). A
    lookup away from every part costs what it did (1 335 instructions here and on main,
    the same bits), and the five ride paths are bit for bit as before (none crosses a
    deck); the slowest of them, on the street, 2 335 568 instructions a step against
    main's 2 335 149 to 2 335 587.
- **The earth behind walls in the set (`ground::Part::Fill`, `Part::WallTop`, stage 2 of
  *drawn is felt*).** The earth behind the 1 015 (1 025) walls that hold ground (its 118 699
  (118 764) triangles, 49 748 (49 780) of them walls' tops, `Backfill::surface` and `Backfill::top`) is part of
  the ground set, kept by its own rule, unchanged: where the level picked is the ground,
  the higher of the two, whatever the earth's height (`SceneTerrain::level_height`; the set's
  other parts are felt at or under the asking height plus the margin). Each wall's earth is
  made once, with the set, when the scene loads (as before, against the ground without the
  set), with the road roughness at scale 1 passed as an argument (`backfill::ROUGHNESS`):
  the one kind not made at 0, because its heights were made at the default before and are
  kept bit for bit (flagged: at another roughness setting the earth is not remade, as it
  was not before). The chunk the earth's segment starts in draws it (the walls' layer,
  shaded per wall segment as before), filed where
  that segment starts, as every part of the set is where its own source starts
  (`GroundChunk::anchor`). A scene brick draws what starts in its own cells, and holds all
  of it. Until 22 December 2026 the whole
  chunk was filed under its corner: where a chunk lies across two bricks' border, the walls'
  earth and the kerbs further than a brick's margin (32 m) into the brick without the
  corner were not drawn. The picture's own faces that close the strip's ends
  stay in `scenery_view::wall_backfill`; the wall's top band is drawn by the wall's mesh,
  under its coping, as before. `without_ground_set` keeps the earth (the baker reads it),
  and nothing else of the set: its other parts' sources (`kerbs`, `platforms`,
  `deck_records`, `decks`, the lines) are empty there.
  - *What is left of the old index.* The earth's triangles are in the one set and drawn
    from it; the old index's own triangle table and lookup are gone. Two pieces of it stay,
    only to reproduce main's bits: its grid's cell test (`ground::FillGrid`, `fill_box`,
    each fill triangle's 2 m cells in `FillMeta`) and, at level crossings, a direct read of
    the earth from the walls (`GroundSets::fill_direct`, with `xing_cells` and
    `xing_fill`): about 210 lines in all. The cell test changes an answer only at a point
    outside a triangle's plan box that the barycentric tolerance (1e-9) still lets in: at
    most about 5e-9 of the triangle's longest plan edge away (8.78 m the longest on
    tusa-cefalu, the coast road's scene: 44 nm; on busa 5.43 m: 27 nm),
    and only where a 2 m line of that grid passes that close. Both go when the earth moves
    to the set's general rule, at stage 6 with the other agreement adjustments.
  - *The same bits.* The earth is felt as main's index felt it, to the bit: a triangle
    counts at a point only where the point's 2 m cell of that index's grid (8 m blocks
    from the corner of the earth's extent) lies in the triangle's plan box as it took it,
    in its arithmetic and its order (`ground::FillGrid`); within a chunk a fill triangle
    is listed in every 1 m cell it meets grown by ten times its barycentric tolerance
    (1e-8 of its longest edge, at least 1 um: `fill_eps`), the same cells the coarse map
    marks for it. While a chunk's bed is built at a level crossing it asks for the earth
    there; that is read from the 59 wall segments whose earth reaches a crossing's box
    (`GroundSets::fill_direct`), not from the chunks, by the same rule. Checked: main's
    index kept in the tests as the reference, `a_walls_foot_feels_as_on_main` (3 524 200
    (3 527 220) points about every wall that holds ground: at its foot 5, 20 and 50 cm
    off the face, on its top, on the earth, 1 um either side of the faces and the strip's
    outer edge; 2 280 405 (2 282 154) on the earth; the same bits through the coarse map,
    through the chunk and through the model alone),
    `the_earth_at_a_level_crossing_is_the_sets` (the same on both packs: 49 802 points in
    the crossings' boxes, 1 618 on the earth); the scratch checksums of `ground_at`,
    `level_height` at six heights, `surface_near` and `surface` over 15.2 million points
    at roughness 0, 0.5, 1 and 2, with the set (the same as before the move) and without
    it (the same as main); `lookup_bench`'s checksum; the five ride paths step by step;
    the set's other triangles the same bits in the same order (683 117, one hash). While the scene
    files were tested, the earth was also held to the counts main's own code gave at d330a8c on
    scene pack 3 (118 699 triangles, 49 748 of walls' tops; on pack 2, at fa0b58d,
    118 764 and 49 780) and, on macOS arm64, to the hash of their bits. In the
    repository, on a made-up town, `the_earths_triangles_are_the_walls_own` holds every fill
    triangle, its part and its bits in order, to a walk over the walls made in the same run (it
    shares `Backfill` with the set, so it checks what the set does with the earth, not the
    earth's builder), and its longest edge to a bound; and
    `every_fill_triangle_in_every_chunk_it_reaches` finds each of them, the same bits, in
    every chunk it reaches. The set's `top` never gives the earth
    (`top_never_gives_the_earth`: at every earth triangle's centre and on a 1 m grid over
    every chunk, 14.2 million points); the earth has no surface of its own (a wheel on it
    reports the model's), and were a caller to ask, a debug build stops and a release
    answers bare earth's grip (`Cover::Grass`, assumed) rather than stopping the physics.
    That the earth's triangles are a chunk's last is asserted as each chunk is built, in
    a release too.
  - *Two walls over one line.* In pack 3 two retaining walls the baker made overlap along
    two segments at (8376, 1183) (walls 713 and 714 of the scene; their two walls in pack 2 did
    not overlap): the same 4 earth triangles come from both, and are drawn once for each wall,
    each in its wall's shade, as on main (`drawn_kerbs_platforms_decks_and_earth_are_
    the_sets` holds such pairs to 4). Felt, the higher of two equal heights is the same.
    A baker's matter, left as it is.
  - *The survey's earth row.* In `drawn_against_felt_survey` the row of the earth behind
    walls has 87 points drawn over 50 cm over the felt level (87 on pack 2 too, the
    worst +4.27 m at (10834.2, 1438.3) on both; examined point by point on pack 2,
    none is the earth (the earth is felt at none of them; the earth drawn is the set's
    own triangles, `drawn_ground_is_never_over_the_physics_ground`): they are the tops and
    copings of walls a few centimetres past the survey's radius for the wall it found
    nearest, counted in the row by nearness. 37 are the parapet (with its coping, 8 cm
    up) on the 4 m retaining wall along the coast road at x 10 800 to 10 905, 13 the tops
    of a flight of free-standing walls stepping down beside it at (10797-10801,
    1423-1425), 37 a seafront boardwalk and its parapet at (10049-10057, 1222-1227). Walls,
    not ground (drawn, not solid: the owner keeps solids pass-through for now); from the road a wheel meets their faces.
  - *Cost.* The earth's chunks: 217 chunks hold some part of the set (104 before), 804 334
    triangles counted in every chunk they reach (121 217 of the earth), 122.9 MB with
    every chunk built (97.3 MB before, plus the old index's 19.2 MB, whose table is gone;
    the walls' strips, 5.8 MB, are kept as the earth's source): 6 MB more in all when every chunk is
    built, less in the game, which builds only the chunks about the car. The coarse map
    marks 296 352 cells in 12 192 blocks (158 850 in 5 250): of the bench's points 627 pass
    it (479), of the streets' carriageway points 2 308 of 140 423 (1 247; 2 287 on pack 3), the other roads'
    20 398 of 1 267 941 (18 934); none of the streets' points is on the earth (the strip
    stops short of a road's formation). A lookup away from every part costs about 1 280
    instructions (1 335 before, 1 340 on main: the old index's own look is gone); at the
    627 marked bench points about 1 880 (1 862 before, 1 838 on main). The five ride paths
    step for 1.8 to 2.8 million instructions, 2-3 % fewer than before (the kerb path the
    same). All 217 chunks build in about 0.3 s (104 in 0.17 s), the worst chunk in 17 ms
    (14 ms). Measured again on main fa0b58d merged (the same scene file): a lookup no
    part's cell holds 1 275 instructions (main 1 330), at the 627 marked bench points
    1 935 (main 1 810); the four ride paths main also has, 1.83 to 2.40 million a step
    (main 1.88 to 2.46), the kerb path 2.79 million; `lookup_bench`'s checksums the same
    as main's.
    - *At load.* `SceneTerrain::new` makes the earth with the set, where main made its
      index: 6.43 to 6.45 billion instructions here, 6.37 to 6.39 on main fa0b58d, 6.38 at
      f5fe431, two counts each (`/usr/bin/time -l`, four loads less one): 0.9 % more, about
      60 million instructions (some 5 to 20 ms, by whether that part runs on one core or
      several, of a load of about 0.5 s on a quiet machine). The wall-clock time,
      alternated five rounds of three loads, could not resolve it on a loaded machine
      (medians 1 037 ms here, 1 155 on main, 970 at f5fe431 in one run; 1 777, 1 857 and
      1 839 in another; each run's spread over 2:1). `without_ground_set` (the baker's)
      now re-marks the coarse map for the earth alone: 140 to 165 million instructions,
      14 to 108 ms (nothing on main, whose earth had its own index). A chunk is built on
      first touch: of the 113 chunks holding only earth the median takes 0.17 ms, the
      worst 1.4 to 5.4 ms over three runs (the largest, 4 558 triangles); the chunks
      holding other parts as before (worst 15 to 17.5 ms, at (13, 0)).
    - *Memory (tusa-cefalu, pack 2; busa's above).* Every chunk built: the set 122.9 MB (main 92.4 MB in 97 chunks, plus its
      earth's index of 19.2 MB, 111.6 MB in all); the process's peak footprint with every
      chunk built 504.5 MB against main's 497.9 MB (+6.6 MB) and f5fe431's 498.7 MB.
    - *Correction (review of stage 2a).* This entry first said the separate index was
      gone. Its triangle table and lookup are; its grid's cell test and the direct read
      at level crossings are not (*What is left of the old index*, above). The decks'
      entry first gave the narrow decks as 3 m wide: 3.0 m is their half width; they are
      6 m wide (and the girder decks 5.2 m, the street deck 13.0 m, the arch 9.2 m).
- **Minor roads lie on the terrain as drawn (`road_view::minor_strip`, stage 2b of
  *drawn is felt*).** A minor road or track (the scene's `minor` lines: on tusa-cefalu 583
  lines, 89.8 km, of which 86.3 km drawn; on busa 1 737 lines, 121.6 km, 118.2 km drawn) is
  drawn as before, a 4 m strip in its own grey, on a layer of its own that casts no shadow
  and, on `low` with the town look, is drawn to 200 m (`road_view::LAYER_MINOR`: lying 12 mm on the terrain, its shadow fell under the
  terrain's, except at the few wall cuts where it stands off the drawn terrain, where its
  own small offset shadow is now gone; and casting it drew one more mesh into every shadow cascade of every chunk
  with a track, 5 to 8 % of the shadow draws in the bench of 2026-12-19), a segment by the chunk its
  start lies in, and only where the segment keeps 3 m from every road's formation (checked
  every metre; `minor_drawn`, the old rule, unchanged: 28 834 of 29 994 segments drawn on
  tusa-cefalu, 39 498 of 40 614 on busa, `minor_roads_drawn_where_they_were` holds both
  counts and the old test segment by segment). What changed is how it lies. Before, each
  segment was one quad from its four corners at the bare ground plus 12 cm: over the
  ground the wheels feel by about 12 cm (the car stood under the picture, its tyres sunk
  into the strip), and on uneven ground its plane cut under the terrain in places (gaps in
  the strip, seen from afar). Now the quad is cut by the lines of the model's 2 m ground
  lattice (`MESH_CELL`, anchored at world (0, 0)) and each cell's diagonal from its low
  corner to its high one, the split `SceneTerrain::natural` and the terrain mesh use (its
  coarser pieces, 4 to 16 m on the same anchor and split, are made of whole lattice
  triangles), and each piece's corners stand on the terrain **as drawn** (`minor_ground`:
  the triangle of the terrain mesh that holds the piece's lattice triangle, in the 32 m
  terrain piece that lattice triangle lies in and at that piece's resolution, from the
  lattice nodes' heights as the mesh takes them, `terrain_y` less the pieces' drop) plus
  a lift, on every graphics setting. So every piece lies on one triangle of the terrain
  mesh, lifted. A plain 1 m grid without the diagonals broke into slivers on slopes,
  folded across the terrain's triangles (the spike's pictures). The strip is now shaded
  in the terrain's facets, one plane per terrain triangle, where the old strip had one
  plane per segment: a small change in its look. The wheels feel the ground as before: nothing was
  added to the ground set or to `m7-scene`, and the five ride paths step for step as on
  main.
  - *Why the drawn terrain and not the ground.* The first version stood the corners on
    the bare ground asked from above (`height_at_bare`). That is the deck under a viaduct
    (the strip climbed from the ground to the deck beside a pier, as a ribbed curtain,
    18 segments at two places under the coast road's viaduct, about (1583, -263) and
    (1635, -244), 10 on busa by (3111, -2789)), and where the terrain mesh is not the bare
    ground (a portal, a cutting) the strip went under the picture (the track over the road
    tunnel's portal at (-9449, -1537) vanished into the hill; 7 130 corners in 296 cells of
    10 m on tusa-cefalu, 3 985 in 221 on busa). On the drawn terrain the strip is that
    terrain's triangle, lifted: never under it, under a viaduct on the ground, at a portal
    over the hill. **Where the drawn terrain and the felt ground differ** (a road's bank or
    cutting, a portal, kerbs), the strip follows the picture, not what the wheels feel:
    that difference is the terrain's own, and stage 3's to remove. Where the earth behind
    a wall is drawn over the terrain, the strip lies on the earth (*On the earth behind
    walls*, below). Counted by `minor_roads_lie_on_the_ground`: the corners seen (the
    strip on the terrain hidden under the drawn earth, or inside a wall's stone, left out) more than 2 cm off the felt
    level at their own height (`level_height` at roughness 0, less the lift) and not on the
    drawn earth's outline, by bake, each named by its scene file's checksum
    (`MINOR_BAKES`): scene pack 4's tusa-cefalu (0xd3fd_bdd8...) 15 943 of 1 943 483
    (0.82 %, bound 0.9 %) in 740 cells of 10 m, its busa (0x46e7_f02c...) 20 530 of
    2 871 343 (0.71 %, bound 0.8 %) in 914 cells; scene pack 3's tusa-cefalu
    (0xa0f2_581f...) 12 335 of 2 004 299 (0.62 %, bound 0.8 %) in 501 cells, its busa
    (0x1618_0ad7...) 20 530 of 2 871 421 (0.71 %, bound 0.8 %). Before the strip lay on
    the earth (every corner counted): 26 766 of 1 875 162 on pack 4's tusa-cefalu (bound
    1.5 %), 13 612 of 1 997 868 and 49 419 of 2 754 393 on pack 3 (bounds 0.8 % and 2 %):
    the strip under the earth was most of pack 4's tusa-cefalu's and busa's. The kinds
    of the corners off it, which add up: on the drawn earth's outline 1 943 (pack 4's
    tusa-cefalu), 11 295 (busa), 715 (pack 3's tusa-cefalu), left out; under felt earth
    inside the drawn earth none; under felt earth not drawn (the wall's top band, drawn by
    the wall) 4 978, 8 030, 607; on the drawn earth over the felt ground none; the rest
    (the terrain's own gap) 10 965, 12 500, 11 728. The ten worst, measured again with
    this change: on pack 3's tusa-cefalu as before: the track over the road tunnel's
    portal at (-9449, -1541) and (-9449, -1537) (-3.13 m, +2.97 m: the drawn hill over the
    bore against the felt ground), a retaining wall's foot at (-9657, -1527) (-2.91 m),
    terraces' earth behind walls at (9348, 1258), (9350, 1262), (8410, 1546), (8424, 1546)
    (-2.4 to -2.9 m: the earth felt, not drawn), retaining walls' earth at (2054, -149),
    (-9695, -1407), (2482, 330) (-2.0 to -2.9 m). On pack 4's tusa-cefalu -2.5 to -3.0 m
    at (-9926, -1441), (-10766, -1098), (-10771, -1100), (-9109, -1707), (-6596, 420)
    twice, and the portal, (9348, 1258) and (2054, -149) as on pack 3 (the new places
    not looked at one by one). On busa (both packs): the track over a tunnel's bore at
    (-375, -305) (+19.96 m: the drawn hill over the bore, the felt level the ground under
    it), and nine corners 4.7 to 4.9 m over the felt level at (-366 to -330, -956 to -871)
    and (84 to 114, -1992 to -1989), among the rest (not looked at one by one). The nine
    worst before, by retaining walls at (4092 to 4096, -3556 to -3580) and (-318 to
    -322, -1000 to -1031) (-4.9 to -7.1 m), were the strip under the drawn earth: gone.
  - *Which terrain piece.* A corner on a 32 m terrain piece's far border line belongs to
    two pieces; asked by its own place (`ChunkGround::surface`, the piece by
    `floor(x / 32)`), it took the next piece's triangle, which differs along the border
    where the two pieces' resolutions differ (by up to the pieces' 5 cm bound on `high`,
    found by the reviewer). Each piece now asks the piece its lattice triangle lies in.
    Measured over every height the strips ask (2.76 million on tusa-cefalu, 3.80 million
    on busa): on `high` none changed on tusa-cefalu, 43 on busa (33 by more than 1 mm, at
    most 1.6 cm, at (-128, -1314), one of the places listed under the terrain in the
    first measurement); on `low`, against asking by place, 42 533 changed on tusa-cefalu
    and 52 171 on busa, by up to 1.49 m.
  - *On the earth behind walls* (`road_view::MinorEarth`, `minor_strip`,
    `LAYER_MINOR_EARTH`). The earth a wall holds (the ground set's `Part::Fill` triangles
    whose wall holds ground, drawn by `ground_set` on the walls' layer, on every setting;
    one rule for the drawing and the strip, `drawn_earth`) stands over the drawn terrain,
    and it is the felt ground there (the higher of the two). The strip used to lie on the
    terrain under it and was hidden: on scene pack 3, 1 561 corners on tusa-cefalu and
    32 593 on busa lay under the earth inside its triangles; on pack 4's tusa-cefalu, with
    walls beside every street on steep ground, 16 127 corners under the felt earth (the
    figure its old bound of 1.5 % was set for). Every lattice piece is still laid whole on
    its terrain triangle (`LAYER_MINOR`, as before). Where earth triangles stand over that
    triangle in part, the piece is also cut by each one's three edges and by the line where
    its plane meets the plane the part lies on (both linear in plan, so the line is
    straight and the cut exact); the part where the earth is higher goes onto the earth's
    plane. Earth triangles are taken one by one, each part keeping the plane it lies on,
    so that where two overlap the highest wins. The parts on the earth are drawn lifted
    12 mm with the earth triangle's normal, in a mesh of their own (`LAYER_MINOR_EARTH`):
    every one planar on the top drawn surface, none spanning a crease between the earth
    and the terrain. A part under 1 mm² is dropped (one kept whole on the lower surface
    left its corners up to 2 cm under a steep earth: found by the test at (6970, 1220) on
    pack 3). The wall's top band (`Part::WallTop`, felt with the earth) is not followed:
    the wall's own mesh draws it, so the strip follows the earth up to the wall and, on
    the terrain under the wall's top, is hidden by the wall. The earth is gathered once per
    chunk (the box of the segments that start in it, grown by 3 m: the strip's 2 m half
    width and 1 m more; each triangle once by its bits) and indexed by the 2 m lattice
    cells its plan box covers; a piece looks only at its own cell's triangles whose plan
    box meets its own, and goes no further where none does (nearly everywhere).
    - *Two layers, and why.* The earth is drawn as far as the walls (their group,
      `LAYER_BUILDINGS`: 1 100 m on `high`, 770 m on `medium`, 350 m on `low`, 200 m on
      `low` with the town work's look); the strip has no range but on `low` with the town
      look (200 m). With the parts on the earth in the strip's own mesh (the first version
      of this change), past the walls' range they hung in the air where the earth is not
      drawn, by as much as the earth stands over the terrain (about 1 m on average where
      the most earth is under tracks), and the terrain under them had no strip. Now the
      strip on the earth has a group of its own with the walls' range
      (`quality::Preset::range`), and the strip on the terrain is whole: up close it lies
      under the earth, hidden by it (the strip on the earth is always above it), and
      beyond the walls' range it shows on the terrain drawn there. A chunk mesh's range is
      measured from the centre of its own box, and the strip's box is centred where the
      tracks cross the earth, up to about 180 m from the walls' box centre; so the strip
      on the earth is given a box centred on its chunk's walls' box, grown to hold it
      (`stream::walls_centred`), and is dropped at the same distance as the earth of its
      own chunk, with no extra draw. Not covered: a segment's strip is built with the chunk
      the segment starts in, so where it reaches onto the earth of the next chunk (one
      segment's length at most, not measured) that part goes with the first chunk's
      walls (or by its own box, if the first chunk has none), up to a chunk's width apart
      in distance from its own earth: there, near the range, a short piece may hang
      without its earth or the earth show without it. Not the walls' group
      itself: that group casts shadows, and the strip must not (a face 12 mm over the
      ground would cast a band 2 to 10 cm wide at a low sun, against a texel of about
      7 mm in `high`'s first cascade); its own group casts none (`stream::chunk_casts`),
      as the strip on the terrain. Not the masonry's group either: its range is 220 m.
    - *Its cost.* One more draw in each chunk whose tracks cross such earth: 58 of the 231
      chunks with minor roads on pack 4's tusa-cefalu, 72 of 155 on busa (16 of 236 on
      pack 3's tusa-cefalu). Triangles: the strip on the terrain as before; on the earth,
      as built on `high`, 26 590 on pack 4's tusa-cefalu and 50 126 on busa (2 688 on
      pack 3's tusa-cefalu), on `low` 26 829, 49 891 and 2 613. The `low` budget's worst
      views draw under 0.5k of them (pack 4: 373k and 370k against the limit of 380k;
      pack 3: 350k and 353k). Chunk build time, the busiest chunk of each scene by earth
      within reach, best of three, once, at a load of about 5 (pack 4): tusa-cefalu
      (-42, -3) 63.6 ms without the earth, 66.5 ms now, 69.5 ms with the earth gathered
      per segment and every earth triangle tried on every piece (the first version's
      way, rebuilt for the measurement); busa (-2, -1) 95.8, 104.2 and 114.2 ms. The
      frame rate was not measured.
    - *Steep earth.* The earth's outer ramps can be near vertical; there the 12 mm lift,
      vertical, is about 0.1 mm square to the face, so on such a ramp the strip may fight
      the earth in the depth buffer (a tiny area: a track crossing a ramp's edge). The
      test holds a corner to its plane within 1 mm and the f32 rounding of its place on
      the slope, which on such a ramp is up to 9.3 cm in height on pack 4's tusa-cefalu;
      square to the plane, the worst corner held is 0.45 mm off on tusa-cefalu and
      0.84 mm on busa (both packs).
    - *Checked.* `minor_roads_on_the_terrain_as_built` holds the strip on the terrain to
      the terrain mesh alone (so its wall cuts are those from before, below), and the
      strip on the earth to the highest drawn ground under each triangle's centroid,
      which must be the earth's (the earth by `drawn_earth`, in f64; drawn in f32 within
      the chunk, far under the 1 mm held): no stray corner and none where the earth is
      not the top, on both packs, `high` and `low`. A sliver alone (under 1 mm wide or
      1 mm²) that misses the triangle found, its centroid within f32's rounding on the
      other side of a border it lies along, is held to the triangle of its own kind within
      1 mm that fits it best (pack 4's tusa-cefalu 4 on `high`, 5 on `low`; pack 3's 1 on
      `low`). `minor_roads_lie_on_the_ground` counts a corner on the drawn earth's outline
      only where, 2 to 5 mm out square to the edge, there is no earth or only earth more
      than 1 mm under that triangle's plane (a step down); two triangles sharing an edge
      are not an outline. None lies under felt earth inside the drawn earth (asserted).
    - *The survey's row* (`drawn_against_felt_survey`) was measured on the first version
      of this change only (pack 3: 877 902 of 895 148 points within 2 cm, against 877 219
      of 894 437 before it), not again.
    - *Pictures* (pack 3's busa, offscreen, the version before this change and this one):
      near, the grey strip runs across the terraces' earth where the earth's own colour
      showed before the first version; from about 1 300 m on `high` and 400 m on `low`
      the tracks run on unbroken over the terraces, none hanging over the ground and none
      missing. The two versions' pictures were not taken from exactly the same place
      (the car, placed `free`, settles differently), so they were compared by eye, not
      by difference.
  - *Where the rule is not exact* (`minor_roads_on_the_terrain_as_built`: on both scenes,
    `high` and `low`, every triangle of the strip as built in its chunk against the
    terrain mesh's triangle as built under its centroid, the corners against that
    triangle's plane plus the lift within 1 mm and the f32 rounding of their places; no
    triangle of the strip over no terrain): exact everywhere but where a village street's
    retaining wall cuts the terrain's triangles along its line (`wall_cut_tri`) under a
    strip, recorded in the test with count and worst offset: on tusa-cefalu one place,
    (8337, 1164), 42 corners, the worst 0.28 m over (`low` 0.33 m); on busa three, about
    (-49, -283) 202 corners, the worst 1.09 m under, (-120, -310) 44 corners, 0.21 m
    under, and (-274, -440) 7 corners, 0.06 m under (the same on `low`). The strip there
    lies on the uncut triangle; the cut parts stand above or below it. Not worked round (a
    strip cut along the wall's line would be a special case; the decided follow-up below
    removes it). At busa's (-49, -283) the strip lies up to 1.09 m under the drawn
    terrain over about 14 m, so the track is not seen there until the baker grades minor
    roads at the next rebake. A sliver of the strip no wider than f32's rounding in plan
    (its corners apart in f64, together in f32) draws nothing and may lie on a terrain
    piece's border, where the triangle over its centroid is the neighbour piece's: the
    test holds it to the triangle there it fits best (on `low` at (9568, 1326), on the
    border of an 8 m piece and a 4 m one, two such corners stand 4.9 cm under the 4 m
    piece's triangle and on the 8 m one's: measured, not a fault of the strip).
  - *On `low`* the terrain is drawn coarser and lowered under the lattice, and the strip
    lies on it as on `high` (above, the same test). The first version, and the second
    before the piece was asked by the lattice triangle, kept the lattice's heights there:
    76 % of the corners on tusa-cefalu (74 % on busa) stood more than 5 cm over the low
    terrain, by up to 1.5 m where the pieces' drop is largest; following the low terrain
    while asking the piece by the corner's place put the strip under it by up to 1.4 m
    along the borders of pieces of different resolution.
  - *The lift* is the road paint's, `PAINT_LIFT`, 12 mm: the same task, a drawn-only
    face over a surface it must win against in the depth buffer. The figure has no
    recorded basis (assumed; flagged): it is what the paint has held with. No depth
    fighting was seen in pictures from 200 and 400 m, at grazing angles, on `high` and
    `low` (still pictures; a moving run was not looked at).
  - *Checked* (`minor_roads_lie_on_the_ground`, both scenes, a terrain of its own at
    roughness 0): every triangle lies within one lattice triangle, and the mesh has the
    strip's triangles, both layers (less 12 of 668 656 on pack 3's tusa-cefalu and 23 of
    968 280 on busa that are degenerate in f32 and dropped); where the strip lies, against
    the meshes as built (above).
  - *The survey's row* (`drawn_against_felt_survey`, "minor roads and the rest of layers
    2, 6, 17 off the track", 192 chunks along the route): on main 10 595 of 861 750 points
    within 2 cm of the felt level (1.2 %; 723 853 between 10 and 50 cm over it); with the
    strip on the bare ground (the first version) 882 145 of 890 987 (99.0 %); now, on the
    drawn terrain, 877 219 of 894 437 (98.1 %), the lift counted inside the 2 cm as the
    crossings' rails' is. Of the rest, 13 012 stand 2 cm or more over the felt level
    (465 by 10 to 50 cm, 9 by more) and 4 206 under it (44 by more than 50 cm, the worst
    -1.52 m at (2052, -148), a retaining wall's earth). The row lost to the first version
    where the drawn terrain is under the felt ground (the earth behind walls, banks) and
    gained 3 450 points where the strip now shows over terrain that hid it. The roads' row
    has 148 points more than on main (1 508 952 against 1 508 804; the first version had
    120 fewer): all under the coast road's viaduct at (1570 to 1649, -276 to -240), where
    the old strip, its corners on the deck, stood over the deck's asphalt at 151 of the
    survey's points (traced, scratch: the strip over a road's mesh at 1 295 points on
    main's strip, 1 144 now, every difference in those five cells). The row also holds
    other drawn things of those layers more than 8 m from the track (its worst over,
    +3.26 m at (10579, 1422), is a station's platform past the row's 90 m radius, as on
    main).
  - *Cost.* 7.7 drawn triangles a metre of minor road against 0.67: the strip itself is
    11.5 times as many triangles as before (tusa-cefalu 665 956 against 57 668; busa
    918 131 against 78 996). Against everything the chunks draw it is small: over the 235
    chunks of tusa-cefalu that hold a minor road, their drawn triangles go from 18.48 to
    19.08 million (+3.3 %); the chunk that gained most, (-43, -4) with 646 segments, from
    91 578 to 105 218 (+15 %). The strip's mesh is indexed (`build_chunk` builds it
    apart and shares a corner between the pieces on one terrain triangle, which carry
    that triangle's normal, `meshes::indexed`; `stream::merge_groups` merges an indexed
    mesh only with indexed ones, one more mesh per chunk that has minor roads): 1 283 916
    vertices against 1 997 868 unindexed on tusa-cefalu (59.3 MB with 4-byte indices
    against 79.9 MB at 40 bytes a vertex; 57 700 triangles of the old strip were 6.9 MB),
    1 755 138 against 2 754 393 on busa (81.2 MB against 110.2 MB); in the chunk with the
    most, (-43, -4), 28 676 against 44 796 vertices, 1.33 MB against 1.79 MB. The
    pieces' own normals, each worked out from its corners, share nothing (5 % of corners:
    more bytes with the indices than without), and sharing a corner by position alone
    (510 705 vertices) would smooth the shading across the terrain's triangles: neither
    was kept. Pictures from fixed cameras with and without the sharing differ by at most
    2 of 255 in any channel (the viaduct, busa from afar, the busa village), 82 pixels of
    1.44 million by more than 8 at the wall-cut place (8334, 1164). Building the chunks,
    timed on the code as committed against main (eed5ecb), once each, back to back, the
    fastest of three builds after a warm one, on a loaded machine (load average about 10,
    so the figures are high for both): (-43, -4), the chunk with the most minor road,
    175.8 → 183.7 ms (+4.5 %); the slowest, (27, 4), 377.8 → 385.7 ms; four more,
    (-51, -5) 29.0 → 32.0, (-50, -5) 49.3 → 55.9, (47, 5) 25.9 → 29.9, (48, 5) 46.2 →
    51.2 ms (+10 to +15 %). The totals over the 235 chunks were not timed again (the
    first version's, unindexed: 8.86 → 9.00 s, lower of two runs alternated, at a quiet
    moment). A chunk now builds only the segments that start in it (the others were built
    and dropped before). The web build builds one whole chunk per job on the main thread,
    so a heavier chunk is a longer single stall there; that was not measured. The frame
    rate was not measured.
  - *On `low`, against the budget* (`low_quality_budget`, every 2 m along the route both
    ways, `low`): the worst view 350.0k → 353.2k triangles against the limit of 360k
    (margin 10.0k → 6.8k: **thin**, one more change of this size would cross it; the limit
    was not raised), the views over the 300k target from 4 km to 6 km of the route, the
    most draws in one view 44 → 50 (budget 150) (main eed5ecb → here).
  - *Decided follow-up (the owner, 2026-12-18): the baker grades minor roads into the
    ground at the next rebake*, not with a rebake of its own: the ground levelled across
    the road's width, as for the roads' formations. Then the strip goes back to about one
    quad per segment (about 0.7 triangles a metre), on ground that is flat across it. The
    clipped strip of this stage is the interim. Consequences: the ride on minor roads
    changes then (the ground under the wheels is the graded one; the five ride paths are
    recorded again with the owner's word); side banks or cuttings where a track runs
    across a steep hillside are new baker work of unknown size; the wall-cut places and
    the gaps to the felt ground listed above are to be looked at again on the graded
    ground.
- **A house's look, and the scenery's, from its own place on the earth
  (`scenery_view::look_key`, `point_key`).** Every choice drawn per house (the village core's extra storeys, facade colours and window
  spacing of fronts and rows, the ±3 % wall shading, headland colours, roof shading, ruin
  and rock shapes) is seeded by where the house stands: the mean of its outline's
  corners, turned into latitude and longitude through the scene's own georeference
  (`m7_scene::world::georef`), on a fixed grid of 0.5 / 111,320
  degree (0.5 m north-south, 0.39 m east-west at Tusa; not whole micro-degrees, on whose
  cells' edges the map's corners, whole tenths of a micro-degree, can sit exactly),
  hashed. Never by its place in the scene's list, nor by the frame its scene is kept in:
  a scene and its scene bricks draw every house
  alike, about any origin (`a_house_looks_the_same_in_a_pack_and_in_bricks`; counted once
  over the 5,346 houses of one real scene). A house added or dropped
  elsewhere changes no other house's look; a house changes when its own outline does, or
  when its corners' mean sits near a cell's edge and a rebake moves it across: rounding
  every corner to 1 cm moves 25 of the 5,346 keys, moving every corner 1 cm east 139
  (the cells are 0.39 m wide that way). Two houses with the same mean look alike.
  The rest of the scenery's drawn variety is seeded the same way, by one point's place
  on the earth on the same grid (`scenery_view::point_key`): a wall's faces' shades and
  its masonry's stones and joints, the earth behind it and a kerb's paving by the wall's
  first point (`wall_key`); a tree's crown shade, twist and shape by its foot
  (`road_view::tree_calls`, no longer by its place in the scene's list). A wall keeps its
  look in a pack, about another origin and in bricks, block by block
  (`a_wall_looks_the_same_in_a_pack_in_bricks_and_about_another_origin`; its masonry's
  joints follow its length in the scene's metres, which the bricks' true metres stretch
  by about 0.3 mm a metre here, up to about 1 mm a metre near a level-5 cell's edges). A
  tree keeps it in every frame and list order
  (`a_tree_looks_the_same_in_a_pack_in_bricks_and_about_another_origin`) except near a
  cell's edge: its foot is kept in f32, a few mm of rounding at tens of km from the
  frame's origin, and of tusa-cefalu's 191,267 trees 1,297 (0.7 %) take another key in
  the bricks' frame, 67 with the pack's origin moved 5 km / 3 km (counted once). Still seeded by the scene's metres
  or a list index: the terrain's per-triangle shading and the hillside olives and scrub
  (the terrain lattice's cells), the ground's colour noise (`ground_look`), the far
  field's ground shading (`stream::far_builder` and the world bake's far ground: the
  point's metres on a 16 m grid), the road surface's, paint's and verge tufts' shading
  (the road's index and distance along it), bridges', tunnels', viaducts' and railway
  bridges' stone shading (the road's index, or the first point's metres), junction
  patch surfaces' shading (`junction_view::patch_surface`: the lattice cell's metres) and
  junction islands' kerbs and planting (their centre's metres).
- **Village core (until 28 December 2026; `scenery_view::in_core`; not on `low`, where it put the budget's worst
  view at 302 k triangles).** Houses within 320 m of Castel di Tusa's
  place point, with a floor under 30 m and at most four storeys as baked, are drawn 0, 1
  or 2 storeys taller (0.2 / 0.55 / 0.25, about one on average; drawn only: footprints,
  floors and colliders stay as baked), and their walls over 12 m long split every 6-10 m
  into house fronts of their own colour (cream, ochre, pale yellow, white, an occasional
  pink) with a pilaster at each party wall.
- **Long blocks (`scenery_view::long_block`; every town).** A building with a house roof
  over 18 m along its longest side's direction (not a station) is drawn as a row of fronts
  cut across that direction every 6-10 m: each front its own facade colour from the town
  palette (neighbours clearly different), its eaves 0, 0.4 or 0.8 m above the block's, and
  on a flat-roofed block 30-70 % of the fronts under a terracotta gable along the block
  (the rest a flat roof tinted towards terracotta); party walls are plain, seen only above
  a lower neighbour. A cut that crosses a concave block more than twice splits the slice
  into separate pieces (`clip_parts`: the crossings sorted along the cut pair up as the
  stretches inside; Sutherland-Hodgman had joined the pieces by walls in the air along
  the cut), each its own front. A party wall is drawn only where its front stands over
  the neighbour across the cut, from the neighbour's roof line up to its own (both roof
  lines piecewise linear between their breaks; a triangle where they cross), facing out
  of its front; no roof overhang, eave or coping over a party wall (`offset_edges`:
  per-edge offsets; an overhang stood 0.35 m over the lower neighbour with no underside,
  a yellow sliver; the flat roofs' coping is mitred and ends on the party wall's line).
  `buildings_are_closed` allows no failure (59 houses failed before). The mid
  detail draws the same fronts, colours and heights and leaves out the shutters
  (`a_building_looks_the_same_near_and_mid`). Drawn only: footprints, floors and colliders stay
  as baked.
- **Markings where carriageways overlap.** Outside the junction patches (beside a node,
  on and off a shared group deck, e.g. km 11.6) a ribbon's section whose carriageway
  overlaps another ribbon's asphalt within 0.8 m of its height
  (`SceneTerrain::on_other_asphalt`; on a structure its level within the asphalt), widened
  by 2 m along the ribbon, draws no centre, lane or median line and only those edge-line
  pieces not lying on another ribbon's asphalt (the outer edge of the union); markings
  resume where the ribbon is alone. Those edge pieces (0.5 m, per side) are decided by one
  table per ribbon (`SceneTerrain::edge_paint`, made on first use): a piece is shown where
  its middle lies on no other ribbon's asphalt at its height and no other ribbon owns the
  surface there; then breaks under 2 m between shown pieces are closed and shown runs under
  3 m between hidden ones (or a hidden run and the ribbon's end) dropped (where two ribbons
  run side by side their edges cross and part again: isolated stubs of edge line and short
  breaks in the outer edge, e.g. along the deck parapet at km 11.6). Drawn and felt alike. The baked junction paint's lane and edge lines are
  likewise left out, in 0.5 m pieces, where two or more ribbons' asphalt holds them
  (`SceneTerrain::asphalt_ribbons`). The ribbon rule is one predicate in `m7-scene`
  (`SceneTerrain::junction_sections`, made per road on first use, and `paint_hidden`):
  the renderer leaves those markings out and the surface query reports asphalt, not
  `Surface::Paint`, there (test `hidden_markings_are_not_felt`). The baked junction paint
  (patch lines) was never felt as paint (only zebra bars are), so it needs no rule there.
- **Gore islands.** A plain verge beside another ribbon's formation is split exactly
  where the surface turns from verge to paved gore (`SceneTerrain::gore_half_plane`: the
  other ribbon's formation edge pushed out by `GORE_GAP`, a straight line locally),
  instead of each quad taking its centre's colour (0.5-1 m stair steps at km 11.6); the
  unpaved rest of a verge facing the other ribbon, a junction patch's verge there and a
  group deck's off-asphalt cells there are drawn in flat-ground grass (`gore_grass`), so
  the island between diverging ribbons reads as grass edged by the asphalt. So is
  anything unpaved on an island enclosed by paving (`SceneTerrain::enclosed_by_paving`:
  within reach of two ribbons or in a patch, asphalt within 40 m in all 8 directions):
  ribbon verges whichever way they face, patch verge cells (the patch's 0.5 m raster
  showed as a stepped tan band at the km 11.6 island's corner), deck cells and the ground
  itself; and no skirt hangs under a formation edge there (it showed as a thin dark line
  in the grass). A lone 0.5 m
  deck cell off the asphalt by its centre alone (at most one corner off) is drawn as
  asphalt. Where an island runs out between two ribbons whose formations overlap (paved
  gore) or onto a group deck (the deck's paved strip between two members), it is drawn as
  grass right to the point where the two asphalt edges meet (`SceneTerrain::island_wedge`:
  off every carriageway, between two ribbons at one height, enclosed by paving): ribbon
  verge quads, deck cells and the abutment's top behind the end line are cut exactly along
  the carriageways' edges (`SceneTerrain::asphalt_edges`), asphalt on them, grass off them
  (at km 11.6 the paved gore's ragged end, the deck's asphalt cells and the abutment's
  asphalt top cut a grey notch with a pale fleck into the island's tip). No skirt hangs
  under a formation edge within 1.5 m of another ribbon's formation (at the island's north
  corner, where the give-way sign stands, it showed as a thin dark line along the grass's
  edge). Drawn only: the tyres still feel the paved gore as asphalt. Debug: `M7_HIDE_LAYERS=1,7` leaves out those mesh layers
  (0 terrain, 1 ribbons, 7 junction patches, 9 structures, ...).
- **No grass on paving (December 2026).** In the village the island rule above took any
  unpaved spot with asphalt within 40 m all round for an island: two grass patches in
  the piazza's asphalt (x 10489 z 1457), a grass strip over half a street, a grass tongue
  on the shoulder beside the main road (x 10600 z 1445), grass wedges in junction mouths.
  `enclosed_by_paving` now needs two distinct ribbons that are not streets (no patch-only
  alternative; the km 11.6 island lies between open roads). What is left of the paving's
  gaps is drawn paved: a raster hole of a junction patch (a component of nodes off the
  paving but within 1 m of it, not touching the patch's border, `fill_holes`), and a
  hole or seam under 3 m across between paved surfaces at about their height
  (`SceneTerrain::paving_hole`: rendering only; the ground, ribbon verge and patch verge
  there take the asphalt's colour, no gore grass). A square's paving is not drawn in a
  seam under 4 m between streets' asphalt (the pale rectangle mid-piazza), and its line
  against a street's asphalt crosses each cell where the street's edge does (interpolated
  on the cell sides; at their midpoints it ran in cell-sized steps, a saw-tooth along a
  street crossing the piazza at x 10812 z 1425). Gore pieces of a ribbon's verge whose
  middle the surface has as asphalt are asphalt, the island wedge's fan is coloured per
  triangle. Test `no_grass_on_paving`: no grass-coloured face of terrain, ribbons,
  patches or structures 0.1 m or more inside paving (asphalt, paint, setts, pavement,
  junction paving, or `paving_hole`) at or above it, in every chunk a road runs through
  (the gore islands' wedge and raised islands' planted tops excepted).
- **Ground strip and verge edge.** Beside an open formation edge (no wall, retaining
  hold, bore, deck or junction patch) the ribbon draws a 1 m ground strip (`STRIP`) from
  the formation edge out at the ground's height along the road, and the skirt hangs from
  its outer edge; the terrain is pulled under it (`edge_pull`): a terrain vertex at
  distance e inside the drawn edge goes to at most Y_edge - m e - 0.15 m, m the steepest
  secant slope of the ground over the next 3 m beyond the edge (0..2), at most 1.2 m
  deeper than that (deeper bared a group deck's abutment backs at km 11.6), so the 2-16 m
  terrain triangles spanning the edge cross it below it (their chords rose above a
  verge on a rising slope: saw-tooth verges, a ragged asphalt edge with spikes, road100
  and road68). The same for a junction patch's verge contour (1 m, 2 m with a kerbed
  pavement; outward along the distance field's gradient: lumps over the patch's edge,
  road97, road70). The strip is not drawn on `low` (triangle budget): the pull then goes to
  the formation edge. The patch's distance field is smoothed three
  times (shallow-angle contours stepped by two to four cells).
- **Contacts.** Guard rails, barriers, walls (retaining, free-standing, parapets, bores)
  and buildings are `Shape::Segment` obstacles with a height range in the app's contact
  (`contact::resolve`; 16 m cells for the broad phase, only those with an obstacle held).
  Rails span the W-beam, 0.45-0.80
  m above the road (`layout::RAIL_BEAM`; was -0.5..+1.0 m), concrete barriers -0.5..+1.3
  m. Kinds: scene rails are `Rail` (compliant), scene barriers `Barrier`, walls and
  buildings `Wall` (rigid); the lot's poles, shrubs, parked cars and perimeter walls use
  the same law (boxes as their four sides, poles as points, all of unbounded height).
  Trees are not obstacles.
  - *Geometry* (world coordinates, any attitude). Each car piece is a box in the chassis frame
    (`contact::CarShape`: a footprint and a height each). The part of a box inside an obstacle's
    height range is projected on the ground and tested against the obstacle there: the normal is
    the obstacle's face (horizontal) and the force acts at the height where the two overlap. A
    piece whose box centre (for the body, cut or not, the whole body's) is above the top of a
    line obstacle (a guard rail, a concrete barrier, a wall or a building side) and that came
    down onto it (the top edges less deep in its lower face than the line is in its side, each
    beyond that face's crush and the rail's deflection there), while the same piece is not
    against the side of that polyline within 6 m, bears on its top edges instead: the face of
    the box that looked down when the contact started, its depth the deepest point of the top
    edges inside the box, along that face's normal. Faces: front, rear, sides, top, bottom (a
    push within 50 degrees of the car's axis loads front / rear). Before (la Peperina through a
    rail on tusa-cefalu, s 21300-21960): the centre alone decided. A hatchback's body box (sills
    to roof) has its centre 0.74-0.79 m up, at the top of the beam (0.80 m), and above it where
    the road falls towards the rail: a side hit became the floor resting on the beam (up to 238
    kN upward, nothing sideways) and the car rode over. The same held for barriers and walls
    with a top: on ground falling towards them a tall body's side hit now stays a side hit there
    too. Another piece's side contact does not stop a piece that came down onto the top (a car
    going over a rail with a wheel still against it rests on the beam). Before (the cause of the
    tusa-cefalu crash): the contact was solved in the chassis plane, with the obstacle's points
    projected along the chassis Y axis, and the force applied 0.27-0.32 m up, below the CG (0.37
    m), against a rail that reached from 0.5 m below to 1.0 m above the road. A rail hit rolled
    the car (a tripping moment the real beam, above this car's CG, does not give), and once the
    car was on its side the projection put the rail deep inside its footprint: the crush ran
    past the plateaus into the 5e6 N/m backstop (2-7 MN, -115 g), the suspension was driven past
    its linkage limit and the step went NaN.
  - *The contact outline.* The five boxes and the front lower edge are measured from the car's
    model file (`model_outline`; the rule and its marks are in `docs/developing.md`, "The
    contact outline"). The body is two boxes, one above the other, where a cabin or a roll hoop
    stands on it (`Cut`), else one. What is drawn smaller than its box (a cabin narrower at the
    roof than at the waist, la Scheggia's hoop over an open cockpit) is met as if it filled it.
    A mirror or a
    number plate that is a node of its own gives way: it touches nothing.
  - *The search.* An obstacle is looked at when it is within the outline's reach of the
    chassis' origin: the distance of the farthest corner of the five boxes, in three
    dimensions, so that a car on its side or its roof meets a wall where its boxes do. A
    contact in progress is followed for the whole margin of the obstacles' grid (3.5 m), as a
    rail that has given way is further off than it was. An outline that reaches further than
    the grid allows for (3.3 m) is refused with its file.
  - *The body's two boxes.* With one box from the sills to the highest point, a pole at the nose
    pushed at the middle of the two, for la Scheggia 0.594 m up, because of a roll hoop 1.2 m
    further back. The lower box alone has its middle at 0.414 m. Each box has its own crush and
    follows the force law below with the strength of the whole body's side, as there are no
    figures for a cabin alone. Where both are pressed on one side they push with the larger of
    their two forces, never the sum: so a flat wall gives a cut body the force of one box, and a
    side is as strong as before. The push is shared between them by force times the height over
    which each is pressed (`body_share`), as an even pressure would be: it moves from one box to
    the other without a step when the car leans, and acts where the one box's did when a wall
    presses both alike. The elastic energy is shared the same way; a rail bends under the shared
    push, at one node of its beam where the two press it side by side. The body touches a line
    as one: each box judges by its own faces whether it leans on a rail or lies on it, and the
    one that comes to it second does as the first (but on her roof, where the bonnet and the
    roof are two surfaces); the face that a wall presses is the lower box's, judged anew on
    every piece of a wall as one box's is (the upper box's as long as it touches alone). So a
    car that swings round to a wall is not held by the nose of one box and the side of the
    other, and one that lies on her side does not catch on the cut. While both touch, a
    face is only pressed inwards: where a wall's end would push the upper box along the face or
    out of it, the lower box alone is pushed. A floor or a roof is pressed in through the whole height of the body. What
    stands above a side goes in with it: where the lower box is crushed by more than the upper one
    stands back from it, the upper one is crushed as far (assumed, and along the whole side). (La Scheggia's stands back 3 cm a side.
    Until that was so it stood out by 22 cm over a flank that a rail had pressed in by 26, and
    caught the end of the next wall 0.4 m above her centre of gravity.) Limits: a car on a side or on her roof that is
    pushed on over a low wall may be found deep on another face at once, as one box is, somewhat
    more often (`nothing_begins_deep_in_a_body`); two things that press one side at once, one at
    each box, count as one push; at a joint of a wall's pieces, where the force of one box dips
    as its corners change over, a cut body's dips less; where the harder pressed box leaves the
    height of an obstacle (the top of a rail stands 8 cm above la Scheggia's cut) the force
    falls to the other's at once; and a car let go gets back a little less than one box would
    when one part is free before the other.
  - *Force law.* Each contact is a car piece face (`CarShape`, faces front / rear /
    sides) in series with the obstacle: overlap of the undeformed shapes = permanent car
    crush + permanent rail deflection + elastic part; normal force = stiffness x elastic
    part (car 1e7 N/m, in series with 3e6 N/m on a rail). Crush and rail deflection are
    elastic-plastic: they grow while the force would exceed their plateau, so loading
    follows the plateau and unloading drops along the stiff elastic line (the crush
    energy is gone; rebound 5-15 % of the impact speed). Crush faces and rail nodes are
    solved together each tick (Gauss-Seidel, monotone 1-D bisections). Damping only on
    the elastic part (2e3 N s/m, at most +30 %); sliding friction 0.4 on steel (rails,
    poles, parked cars), 0.5 on concrete.
  - *Car crush* (light spaceframe car, 640 kg), plateau knots, then a 5e6 N/m backstop
    up to a cap where the load path gives way (front 400 kN, rear 300, sides 200, top
    160, bottom 220, wheel corners 150; beyond it the face deforms at the cap):
    body front 70 kN, 160 kN at 0.6 m, 250 kN at 1.1 m (nose, frame bay, engine,
    bulkhead: 70 kJ in 0.6 m, 170 kJ in 1.1 m); rear 60 / 120 @ 0.5 / 200 @ 0.9; sides
    35 / 60 @ 0.25 / 120 @ 0.45; wheel corners (wishbones bend, wheel driven into the
    frame) 25 / 43 @ 0.3 / 93 @ 0.8; top (roll hoop, scuttle hoop) 30 / 60 @ 0.25 / 100 @
    0.5; bottom (floor on the lower rails) 40 / 80 @ 0.15 / 140 @ 0.3. Crush is per piece
    and face, kept until the car is reset. The solve ends with every face at or below
    its plateau, so the total contact force is at most the sum, over the faces in
    contact, of cap x 1.3 (damping) x sqrt(1 + 0.5^2) (friction) (`face_force_bound`,
    `ContactStats::force_bound`); the crash tests assert it every tick.
    A known point: the front's depths are estimates of the energy taken, not places of parts
    measured on the car, and they were set with la Scheggia's nose at 1.72 m ahead of the
    wheelbase's middle; her file has it at 1.563 m. Counted from there the physics frame's
    engine front is at 0.59 m of crush, its engine mounts at 0.86 m and the footwell's bulkhead
    at 1.26 m (`assets/cars/scheggia/car.ron`, nodes LR, EM and SB). So the stiff part, from 1.1 m on, now
    begins 16 cm further back on the car than it did: 24 cm behind the mounts, 16 cm ahead of
    the bulkhead. No figure was changed for it.
    A wheel corner is used up when it is crushed by its own length, height or width (the box's, from
    the car's model; across, until the body's side has been pressed as well): it no longer pushes, and
    what stands behind it, the body or the next wheel, meets the wall. Its last stretch, as long as
    the tyre gives before the rim bears (`Rim::bottoming`, 85 mm for la Scheggia; 68 mm at least, for the solver), is the far side of
    the tyre: its strength goes evenly to nothing over it, not all at once
    (`contact::corner_strength`; that it goes evenly, and as far the other ways, is assumed).
    Where the thing is so low that it passes under the body, or that the body slides up on to it, as at
    the end of a low retaining wall, nothing stands behind the corner to take over: there it has no
    end, and is crushed on by more than its own size (`contact::Stick::low`; once so, it stays so
    while the two touch, since the body dips as the corner goes). Measured on 80 hits of la Scheggia
    and la Berta against such walls (50 to 130 km/h, from the road and from 1.5 m above what lies beyond),
    beside the game before the two boxes: a car that crosses does so at the same speed within 3 km/h, or
    slower, but for six hits, at tops 1 to 3 cm above the underside, where she was held and now goes over
    at 14 to 29 km/h: la Scheggia at 130 km/h and 15 degrees, 1 cm, at 23 from the road and at 20 from
    above, and 3 cm, at 20 from above; la Berta at 90 km/h square on, 1 cm, at 20 from the road and at 14
    from above, and at 130 km/h and 15 degrees, 3 cm, at 29 from above. Five of the six are the same if
    no corner is ever used up. Until 29
    December 2026 it had no end: at the end of a wall a corner 0.60 m long was crushed by up to 1.94 m
    and pushed all the way.
  - *The end of a wall or a rail* is round, `r` beyond the end of its line, and its top is as long as
    that (`contact::beyond_the_ends`): whether a car lies on it or runs into it is asked with the round
    end counted in, as it is asked of its long side. Until 29 December 2026 it was not. A car whose
    middle stood higher than the top was taken, as she touched the round end, to be lying on top of it, so
    nothing pushed; and as the line itself came into her, already deep, its side pushed her aside. At
    90 km/h la Berta went on at 88 along a wall 1 m high or a guard rail that met her middle; now the wall
    holds her and she passes the rail's end at 10. The end of a guard rail still lets some cars by, slower:
    before her middle or a front wheel la Gipippa passes it at 61 to 62 km/h of 90, il Camoscio, la Peperina
    and la Paciosa at 53 to 56. La Scheggia's wheel stands outside her body and meets the rail alone: she
    passes at 75 (61 before a corner could be used up); before her middle, at 18. A car on her side whose
    bonnet slides along a wall's end meets it with the cabin's windscreen or rear once it gets there: the
    two parts of a cut body share a pressed face, but not the top, where they are two surfaces. A car
    that lies on a wall is borne as far as its round end, and lies on the next one too, over a gap or
    round a bend, if its top is no deeper in her floor.
  - *Passivity.* A face's normal force gives back no more work than it took from the
    car: each face keeps an account of the work its normal force absorbed (power at the
    start of the tick), never more than the elastic energy it stores now, and where the
    force would do more work than that this tick it (and its friction) is scaled down.
    This matters where the geometry is approximate (a box sliding over an edge, a
    contact that appears already deep): there the depth does not follow the car's motion
    and the force pumped energy in (a fuzz case gained 2 MJ, one 73 kJ). It also takes
    out some rebound: glancing rail hits now leave along the rail rather than at a few
    degrees off it.
  - *W-beam rail* per contact: 20 kN (posts turn in the soil), 60 kN at 0.45 m, 90 kN
    at 0.9 m (post bending, beam tension), then 2e6 N/m (taut on flattened posts: about
    1 m at most). Deflection is kept at 0.5 m nodes per rail segment for the drive in
    that scene; a dent spreads along the beam with a slope of at most 0.2, across joints
    into the next segments. Each node also keeps the side it was last pushed further to
    (against the contact's normal; the other sign in a piece built the other way round),
    which no force reads.
  - *Rails as drawn* (`rails_view`): a bent piece is split at its nodes, each drawn at its
    deflection across the piece. The end two pieces share is drawn at the mean of what the
    two say there, which differ by up to 5 cm (0.2 times half a node: pieces are not whole
    numbers of 0.5 m, and a dent crosses a joint by the metres of beam); so the drawn end of
    a piece can be up to 2.5 cm off the line the car meets. At each point two spans share,
    inside a piece or between two, the beam's faces stand off it along one direction, across
    the mean of the two spans (`shared_side`), so the beam has no slit where it kinks (three
    rails meeting at one point, which neither scene has, keep each its own). A hundred
    dents 1 m deep add 10 390 triangles on the coast road and 10 640 at Busa, about 105 each
    (counted once; `rails_view::tests::ten_dents_and_their_triangles` holds a dent to 112).
    Making the rails of the
    chunk with most of them again (Busa, 569 m, 8 860 triangles) takes 0.4 ms on an Apple
    laptop, and looking up its pieces' obstacles, once, 0.2 ms
    (timed on 2026-12-24).
  - *Geometry.* A contact keeps the side of the line and the car face it was made on
    while it lasts (a deep crush does not flip to the far face). A line contact whose
    piece no longer has a corner within the segment's span becomes a contact with the
    segment's end, never a line contact on the far side (the body's centre may be past
    the undeflected line of a rail pushed back further than half the car's width, and
    that side would push it on through). A new contact on a segment of a polyline within
    6 m along it (past a car's length; assumed) of one in progress takes its side: the
    chain is followed through segments of the same kind joined end to end within 30
    degrees, the straightest at a fork (a wall joined to a rail's end does not take its
    side). Segment ends where the polyline goes on within 30 degrees are not ends (no
    snag at joints); one contact per car corner where two segments meet.
  - *Checks* (`crash_tests`, CFC 60 peak of the CG deceleration, raw 1 kHz and 10 ms
    mean reported too): rail 10 deg 90 km/h 7.8 g, leaves along the rail at 80 km/h;
    rail 25 deg 87 km/h 14 g, 0.17 m rail deflection, slides along it at 53 km/h;
    concrete head-on 50 km/h 34 g, 0.44 m crush; concrete 80 deg 94 km/h 59 g, 0.89 m
    crush; worst of a 10-90 deg sweep 61 g (the old rigid penalty contact gave 97-220 g
    there). `impact_tests`: the recorded tusa-cefalu hit replayed on the scene (129 km/h,
    about 18 deg, into the left rail: 244 kN peak, 39 g, 11 deg of roll, redirected;
    the recording reached 2.99 MN and NaN) and 25 variants of it (135-160 km/h); rail
    hits at 20-30 deg and 100-160 km/h on flat ground (no roll-over, at most 32 deg of
    roll); cars dropped onto a rail flat or on the roof, slid into it on their side,
    rolled into it at 100 km/h, flying over it, wedged between it and a wall, nose
    first into a corner, head-on into its end; and a fuzz of 1000 random impacts (30-220
    km/h, any attitude, airborne or not; rail, barrier, wall, a corner, a rail end).
    All: finite, no fault, the force within the bound every tick, no more than 200 g
    from the contacts (the fuzz peak is 155 g, a 218 km/h nose-down hit into the wall),
    mechanical energy (`Car::energy`) never above its start (within 1.5 kJ; the fuzz
    worst is 2 J), and the car out of contact (or pushed with under 1 kN) or at rest at
    the end. `rail_tests`: every car sliding along a rail of 1 m pieces at 100-130 km/h
    and 15-25 deg, also with the rail 0.15 m below the car's ground (contained, no
    floor on the beam, no contact on the far side), every car dropped across a rail, a
    barrier and a low wall (rests on it), and every car into a wall that holds 3 m of ground.
    Tumbling (`impact_tumble_*`): into the wall beside a made-up road (road setup, 3rd gear,
    35 deg at 100-140 km/h; hits of this kind faulted before the body-contact crush limit),
    and an ignored sweep of 162 wall hits along it (both ways, 10-35 deg, 100-140 km/h) plus
    100 cars spinning at 8 rad/s dropped onto flat ground: no fault, wheel travel under 0.42 m
    (in chassis axes, frame twist included), coil-overs at most 0.10 m past their stops' first
    contact. On a real road's walls the worst were 0.38 m and 0.085 m; before the limit, 26
    faults and travel up to 0.60 m.


### Drivable areas (village streets)

`bake::network::links` takes the spec's areas (`network::AreaShape`): street-class ways
inside them, and the ones sharing a node with those, become links; edges inside an area
cost nothing in the route-distance Dijkstra, so their streets are not cut at the reach,
and a street leaving the area ends at its next junction or the reach; a single edge
outside the area running between two nodes of kept streets is kept too, so two streets
leaving the area (or a street named in the spec) are not left a gap apart (Castel di
Tusa's station lane, the end of Cefalù's Via Antonio Gramsci; a stretch split in two, at
a node of another way in the network or mapped as two ways, or one reaching only streets
the first pass did not take, stays out). Two one-way edges are chained into one ribbon
only where one arrives at the node and the other leaves it (Via Antonio Gramsci and Via
Luigi Pirandello both leave one junction and stay two ribbons). A line shorter than
`network::MIN_LINE` (10 m, the shortest `bake::street` builds) is no ribbon of its own:
OSM often maps a street's last few metres, from its junction with another street to the
road it meets, as a way of its own (Lampare's Via Turrisi, 9.9 m down to the coast road,
below the node where Via Medici leaves it). `network::attach_short` joins such a piece,
when both its ends meet a road, to a line of at least 10 m ending where it does (the one
of the same name first, then the longest; one-way into one-way with the traffic going on,
two-way into two-way, never across the route), so the street reaches the road and its
junction; a stub ending at nothing, and a piece only other short pieces meet (the forks
of a junction mapped as a small triangle), stay out. The bake report lists every short
piece and what became of it. `bake::street`
builds each one: a tighter profile (`PROFILE_STREET`, grades up to 35 %, vertical
curves no tighter than 25 m), pinned to the ribbons before it; widths per metre from
the tag, the orthophoto or the class default, at least 3 m, shifted and narrowed against
the OSM footprints (rays and outline points each side, 10 cm clearance plus a 25 cm
verge), the inner side limited to 0.7 of the bend radius so a ruled quad never folds;
kerbed pavements where 0.9-1.8 m are left to a facade within 4 m. A line drawn along a
wall (a few centimetres inside it, or its outline points either side of it) counts the
wall on the side the footprint lies, so the carriageway moves off it into the room the
other side has (Cefalù's Via Giovanni XXIII). A dead end (no other street's junction
node within 3 m, on no earlier road's formation) is cut back past the last place in its
half of the street where the façades stand closer than the narrowest street (2.5 m:
nothing a car could reach lies beyond; Cefalù's Vicolo Macello), and one that stops at a
house's wall until the wall is 1.45 m ahead. A dead end left with less than 45 m² of
free paving in a 7 m disc round its last 3 m (room for a three-point
turn in a 5 m x 9 m bay, an estimate) stays drivable and gets a no-exit sign
(`prop::NO_EXIT`, its `value` the street) at its mouth, on the right going in: walking
back from the dead end, once 2 m clear of every other road's formation, the first point
within 1 m of one (else the end of its open stretch), no further in than half-way; off
the verge, or on it where a house, a wall or another road takes that place. A region
bake signs only the ends inside its box (its cut streets are not dead ends). Cefalù's old
town had 11 (bake of 2026-12-17), the narrowest Via Pierre at 1.62 m at a corner (the
lanes signed so are held to 1.6 m, the other streets to 2.2 m). A passage through a
building (`tunnel=building_passage`) is no street, though cars may use it: no opening is
drawn in the house (Cefalù's Via Pierre, permit holders only, 3 m headroom). A one-way
street whose only way in is such a passage is no driven street either
(`network::behind_passages`, its continuation too): built as a dead end entered from its
far end, against its one-way, Via Pierre was 24% steep with a bend barely wider than a
car, and the street drive could not get through either way. That is a default awaiting
the owner's word; the other options are its corner's real splay measured from the lidar,
or the passage built through the house. The cross-section
(`terrain::Lateral`) adds the kerb (`KERB_UP` 0.12 m over a `KERB_CHAMFER` 3 cm
smoothstep) beyond the asphalt on a kerbed side, the junction raster carries a kerb
layer added outside the paved edge, and `Surface::Stone` / `Surface::Pavement` give the
grip. In the cell index a street may appear once per pass through a cell (loops,
hairpins; a pass is a run of consecutive samples, so a loop that comes back near
itself keeps both); the nearer pass wins. A street's formation ignores a higher-priority
road's embankment beside it (its own plane wins). Format v4: per sample `kerb[2]` and
`surf`, per patch an optional kerb raster (cm); v3 files are still read.

Streets sharing an OSM node with an earlier ribbon are pinned to its height there, so a
junction patch is level with every street in it. After the street widths, a deficit pass
keeps both halves at 2.2 m together (the outer side of a bend gives first, then the verge
down to 5 cm). `street::fit_route` narrows the route's verge (to 0.25 m) and, if needed,
its half widths (to 3 m) where they run into footprints inside a drivable area, eased
only near the changes so the route elsewhere is unchanged to the bit.
`features::seat_buildings` (before the junction patches) cuts the ground under each
footprint in the area and in a 6.5 m strip to its street down to the street edge (at most
4 m), so no bank stands between pavement and facade. A footprint that reaches onto a road,
anywhere in a scene, is cut along the road's edge (`features::off_the_roads`): marching squares
on a 0.2 m grid laid along the footprint (0.05 m where that leaves a side on the road), each
crossing found by halving, the outline then reduced to within 3 cm with its corners put back;
the wall stands 6 cm from the edge. Its sides are asked for a road every 5 cm. The edge is
the formation's, and in a junction patch the paving's (in a drivable area) or that of the
patch's 1 m verge. A road through a building leaves a house on each side; one wholly
inside it leaves it as mapped, and the report names it. What is left is built
from 3 m2 and 1 m of depth on (assumed: less is no house); a building with nothing left is named
in the bake's report. The rule reads the footprint and the roads at it alone, so a brick baked
by itself holds the same houses. Railway decks over a
street take their clearance from the lidar (median DSM minus street, 2.2-8 m), else OSM
`maxheight` + 0.1 m, else 3 m. Each deck is one straight slab between the way's ends,
with parapets. The lidar classes these decks as ground, so `ground::rail_underpasses`
lowers the nodes in a 3.5 m corridor along the street under each deck to the street's
level, and `ground::shape_embankment` reshapes the railway embankment for 30 m either
side of each deck as a clean bank (crest = median across the track, 1:1 down to the
median ground 11-15 m off it, raised at most 0.8 m, faded out over 3 m across and 8 m
along). Measured for Castel di Tusa (rail level = lidar along the track either side of
the deck; street = DTM beside the deck; clearance = rail - street - 0.9 m deck):
way 199397118 (Via San Giovanni Bosco) rail 7.64 m, street 2.70 m, 4.04 m, built 4.5 m
from the DSM over the street; way 244696198 rail 8.66, street 5.00, 2.76 m, built 2.6 m;
way 1088476803 (OSM maxheight 2.8 m) rail 8.05, street 4.34, 2.80 m, built 3.0 m;
way 1454244886 rail 8.65, street 4.54, 3.21 m, built 3.1 m. No clearance is a guess any
more. Its abutments are retaining walls on
both street edges up to the deck's underside, continued as wing walls (up to 12 m) while
the embankment stands 1 m or more over the edge; no other retaining wall is placed
there. A village retaining wall that ends within 12 m of a house standing 4 m or less
from the road runs on to it and turns in to the footprint. In the gaps under 6 m between two seated houses (up to
18 m from a road's edge) the ground takes the lower of their road levels.
In the join of the scene bricks (`join/seat.rs`) a house from an open technical map is seated by the road it faces: one with another road
between is not its own, and the ground is lowered on the house's side of that road alone. So the bank between two roads at two heights
stays as measured, and with it the wall that holds it. A house of OpenStreetMap lowers the ground across its street too.
A house from an open technical map is as high as the median of the lidar's surface in its outline: a flat roof lies at it, a pitched one has its
eaves half its rise under it. OpenStreetMap's houses go by the 90th percentile. (Mean distance to the surface over 35 such houses of one
hamlet: 0.76 m with the median, 1.23 m with the 90th percentile; an outline there may hold roofs at several heights.)
On ground made from a map, where no lidar was flown, it has no measured height and gets one by the size of its outline, as a
house of OpenStreetMap does that has none.

Ground beside streets: outside every formation the embankments of the non-street roads
are applied in priority order, then each street's on top, weighted by distance against
every other road's edge (`u_other^4 / (u_street^4 + u_other^4)`, a distance stretched to
infinity where its embankment fades out), so every edge meets its own road and the
ground between two roads at different heights is continuous (before, a route's fill
slope a few metres away stood over a street's edge). A wall is built between a street
and an earlier road it passes without meeting wherever their edges differ by more than
0.3 m and by more than the gap (steeper than 45 degrees), at the lower one's edge. In a
drivable area the retaining-wall pass runs on every ribbon (the route too) with closer
limits (10 m from road ends, 3 m from other formations), walls every cut of 1.5 m at
2.5 m from the edge whatever the ground's slope beyond, and fills where the ground falls
away (the street's fill face is then vertical, the wall's top a 1 m parapet). The terrain
mesh lowers its vertices within 2.1 m of such a wall on the high side to the low side's
level, so the triangles across the step rise behind the wall instead of poking out as
shards. In the cell index a street's passes are the local minima (3 m prominence) of the
distance to the cell's centre, and a walk stuck between two segments (past where the
sections of a tight bend cross) looks 15 segments either way. Behind a retaining wall
near a street the scenery draws an earth strip at the wall's top from its back face over
that 2.1 m (`scenery_view::wall_backfill`), so the lowered mesh is never seen past a wall's
end (this was the dark "arch" beside the Via Nazario Sauro deck). Railway abutments are
backed by ground cut to a 1:1 bank from their tops (and raised to them on the bank side).

Features OpenStreetMap lacks (`bake/digitised.rs`, data in the scene's feature file
`crates/m7-scene/features/<scene>.ron`, a hand-made spec: outlines measured
on the orthophoto and the lidar, which are only a reference and never copied into the
scene): squares and car parks (`junction::Square`; the level is the lidar ground on a
1 m raster, 5x5 median, Gaussian 2 m; their cells join the junction raster as asphalt,
eased into the adjacent street over 5 m, smoothed over the square and drawn in a lighter
paving colour, paint kind `SQUARE`; a square cell within 4 m of a ribbon at a different
level is left out, and a cell between two ribbons whose levels differ by more than
0.5 m is not paved across), the seafront car park's parapet (0.6 m) at the beach edge
and the harbour jetty (a 4.5 m solid mole, top 2.9-2.0 m). Terraces (`bake/terraces.rs`):
risers of 1-4 m between two treads in the lidar ground (riser steeper than 1:2, treads
flatter than 1:3, 10 m or longer, not on a road bank, a building, the railway bank or
asphalt in the orthophoto) seed dry-stone walls (a run of 4 m or more), each followed
along its riser in 1 m steps from both ends, snapped to the steepest point within 1.5 m
downhill, as far as the riser runs (it stops where the slope falls under 0.35, the drop
under 0.8 m or over 5 m, at a building, a street, a patch, a formation, another wall or a
turn over 35 degrees per step) and kept when 12 m or longer: contour-following walls, 50
of them, 3.7 km, round the village; solid within 10 m of a street and drawn only farther
away (wall kind `TERRACE`); the benches are planted as the
village's photos show them, olive and citrus groves (`terraces::groves`): on a 2 m raster
of the lidar ground a bench is a cell whose fall over 2 m is under 0.25 and over 8 m
above 0.2 (a flat step in a slope), not within 3 m of a street or a building, off the
paving, the patches and the formations; benches of 60 m2 or more get trees on a 6 m grid
with a hashed +-0.5 m jitter (regular rows), at least 3.5 m from any other tree, where the orthophoto (if it
covers the spot) is green or dark rather than asphalt, roof or bare ground: citrus (tree
kind 7, dark green, 2.6-3.4 m) within 30 m of a house, olive (kind 6, grey-green, low and
round, 3.2-4.6 m) elsewhere; each terrace wall's tread gets two rows along the wall's
line, every 5 m, 2.5 m and 6 m uphill of it. In Castel di Tusa: 1158 olive and 219 citrus
trees on 290 benches.
Risers on road banks (asphalt beside them in the orthophoto, or within 6 m of a
formation) are not terraces.

The railway (`bake/railway.rs`). The main-line tracks of OSM (`railway=rail`, no
`service` tag) are chained end to end into lines (the route's line and the Tusa station
loop), sampled every 2 m, smoothed over 10 m, and their curves eased to 250 m radius or
more over 40 m chords (the track moves up to 4.9 m off the OSM line; the smallest radius
left is 265 m). Each line gets a design profile through the ground under its ground
stretches (bridges, tunnels and the 8 m under road decks have none): the long trend of
the ground, taken midway between the lowest line over it and the highest line under it
that keep a gradient of 0.96 %, then smoothed by two 100 m box filters (vertical curves
over 5200 m radius). The rule is local: 1 m of misfit reaches about 100 m along the line,
so a steep place leaves the track beyond it on its ground. The decks the village's streets
pass under are held: each deck's samples are levelled to their mean and the profile passes
through them all by raised cosines, from one deck to the next where they stand near each
other, else down to nothing 350 m away (0.06 m at most left over); the decks are then
re-levelled to the track (up to 0.21 m, the abutment walls' tops with them). A second
track within 12 m of a longer one takes its level (the station loop), ramped between.
The fine ground is shaped to the formation: level for 3 m either side of the centre, then
1:1.5 cut or fill slopes back to the natural ground, out to 25 m (the last 3 m blended),
blended out from 6 m to 2 m beyond a road's formation, not within 4 m of a bridge end,
and up to the face of a tunnel portal (no hill on the track in front of it); 58,000 nodes on the Tusa - Cefalu route, cuts up to 6.1 m, fills up to 10.8 m.
Beside the track a road's embankment fades out before the railway's formation (at the
track's lateral distance less 3.5 m, at least 6 m past the road's formation, eased along
the road at 0.5 m per metre; only where the track runs within 32 degrees of the road's
direction, or where it ends beside the road at a portal): the road and the railway each keep their own level, at runtime from the
scene's railway lines. Within 40 m of a tunnel portal, where that fade would reach over the
track abreast of the road, the road is held instead by a vertical masonry retaining wall at
its formation edge (`Lateral::hold`, walls from `SceneTerrain::portal_walls`, none where
road and track lie level): the track's approach and the portal's arch stay clear at
formation level (10 walls, 88 m on the Tusa - Cefalu route, among them beside the portals
at (-1884, 448), (-1609, 419), (3821, 257) and (8164, 1220)).
At each portal the cutting reaches the face: between the wing walls (5 m either side of
the centre) from 7 m in front of the headwall to 2.5 m behind its face (under its 3 m deep
top) the ground model, and a junction patch's surface off its paving, is at most the
formation, so the arch stands open at formation level across its width (the ground at
the face is within 0.1 m of the formation at every portal; off a road's
formation). The drawn headwalls (railway: `structures_view::portal_scenery`, road
tunnels: `portal`) keep their full height only over the arch and a 1 m frame beside it
(`PORTAL_PIER`), and over the opening come down to the arch ring (1 m round the vault)
where the ground beside is lower; beyond, past a 0.3 m chamfer, the top is 0.3 m over the
higher ground just off the wall's front and back, so on a hillside the wall steps down with
the slope instead of standing as a slab over the falling ground (test
`portals_follow_the_ground`: on every portal the top beyond the frame within 1.5 m of the
ground beside it, and the walls near them likewise; worst 0.70 m). Masonry wing walls (`railway::portal_wings`, scene retaining walls) hold the
hill either side where it stands at least 0.8 m above the formation (30 on the Tusa -
Cefalu route, 176 m). Where a track crosses a road's asphalt at
grade (more than 35 degrees to it, away from bridges) it is a level crossing: the profile
is held there with the rails' tops (formation + 0.6 m) flush with the road, whose own
surface is unchanged - three on the SS113 west of Castel di Tusa, all OSM nodes shared by
the road and the track, the lidar showing both at one level: (-886, 365), (-2930, 493),
(-4914, 154). At run time (`SceneTerrain::crossings`) the ground off the asphalt there is
kept at most 2 cm under the rails' tops within 3 m of the track (rising 1:2 beyond, and
past the crossing's ends 6 m beyond the asphalt), so nothing stands over the rails; the
app draws dark flangeways inside the rails, and on each approach, on the traffic's right,
a St Andrew's cross on a post and a raised red-and-white half barrier, with a small
relay cabin beside the track (drawn only, not solid). Station loops and sidings (OSM
`service=siding|yard`) are drawn as tracks too, at the main track's level where they run
within reach of it; a second track's bridge lying within 7 m of the first one's widens
that deck (Via Filippo Juvara, (-10602, -1485)). Stations (`building=train_station`: two storeys, ochre, hipped tile roof; drawn with a
white string course and surrounds, three round-arched dark doors on each long side) get a
0.3 m platform with a pale edge along the nearest track on the building's side (about
150 m) and portal gantries every 54 m spanning all tracks there instead of masts within
85 m of the building. Palms (tree kind 8) stand on the SS113's sea side through Castel di
Tusa (22) and by each station (4). Under the bridges the lidar ground model often runs on as a bump (the
deck's smear in the filtered ground): under a bridge drawn as one (1.5 m or more over
the ground somewhere), the ground within 4 m of its centre line is taken down to the
mean of the ground 8 m either side of the deck (the stream bed or road that passes
under), blended out over 3 m: under (13484, 1572) the stream bed lies 2.8 m below the
arch's soffit, under (12956, 1514) 3.3 m below the girders, Via Filippo Juvara under
(-10600, -1486) 3.8 m.
The track is continuous at its only join (the Tusa station loop meets the main line at
both switches within 4 cm, at the same level), and the masts stand 2.4 m off the centre,
on the bridge decks (3 m half width), none in the tunnels. Structures: every OSM bridge stretch not already built over a
street is a railway bridge by its length and height, a steel plate girder deck under
15 m (scenery kind `RAIL_GIRDER`: girders under the deck's edges, stone abutments), a
concrete viaduct over 150 m and 15 m high (none here), a masonry arch viaduct otherwise
(`RAIL_ARCH`: warm reddish-brown masonry spandrels with a lighter stone coping over round arches about 10 m apart on piers, a solid
wall where the deck is too low for an arch; a bridge under 24 m gets one arch up to 12 m
wide over the lowest ground, the stream bed); a mapped bridge less than 1.5 m over the
ground model (a culvert: two, at (-11347, -1385) and (-11893, -1410)) is not drawn - 13 bridges, among them the five-arch
viaduct behind the fishing beach (56 m) and the 154 m arch viaduct east of the village;
every tunnel end inside the area gets a portal (24). The bed (ballast bank, concrete
sleepers every 0.6 m of line, drawn to 350 m, and rails) is the ground set's, drawn and
felt alike (*The railway's bed is felt* below); drawn only: masts every 50 m with the
contact wire, and caps where a bank stops at a deck. The bank's sides reach from the
shoulders' foot to 0.5 m under the lowest ground at the foot and 3.5 m out (at least
0.6 m; none on a rail deck or over ground more than 15 m down: a bridge; not drawn on
`low`), so no daylight shows under the ballast where the terrain lattice dips between
its nodes; plate girders are
webs 6 cm thick with a bottom flange (two faces on one plane showed one's back). The test
`rail_profile_is_smooth_and_on_formation` checks the drawn track: gradient at most
1.2 %, vertical radius 3000 m or more (50 m chords), horizontal radius 250 m or more (40 m
chords) and the ground under the track's centre within 0.3 m of the formation at 98 % of
the checks away from bridges, portals and roads (13 of 1556 are not, at tunnel mouths).

Landmarks (`bake/landmarks.rs`, their points in the feature file's `landmarks`, digitised
from orthophoto crops with the lidar's heights over the ground drawn on them, Tusa - Cefalu only): Torre Selichente, the square
stone tower (9 m, 12 m high) drawn as a coastal watchtower (roof kind `TOWER`: honey limestone, battered lower third, a door and two small high openings, a parapet on corbels with merlons, flat roof) where the lidar shows a 14 m peak and the orthophoto its
square roof, 9.9 m west of the owner's point, with its low plastered annex under a tiled roof, the lawn, a gravel forecourt and a
gravel drive (a made-up street, `torre_lane` in `crates/m7-scene/features/tusa-cefalu.ron`: no track down the 40-50 % slope
shows in the data) leaving the SS113 at an OSM node east of the tower and running west
below it over the railway's tunnel and down to the yard; Camping Lo Scoglio's
caravans (some with awnings or a parked car) and tents on the pitches between the beach and the SS113, jittered off their rows, its
access lane (the OSM service way 1160644880, built as a street though outside the village
areas: `Spec::streets`, profile cut and filled to at most 12 % plus 2 % where it is
pinned to the SS113, 14 % in the bake) from the SS113 at (8413, 1197) down along the
pitches, its gravel continuation, and a brown name sign beside the SS113 12 m east of the
mouth, the board across the road, lettered on both faces (prop `NAME_SIGN`); the
castle on the headland's tip, a 17 m ruined tower in an outer bastion (4.5 m, no roof)
joined to the old enclosure walls; nine rock islets off the tip and a breakwater of 12
boulders (roof kind `ROCK`: irregular peaked low-poly masses) at the fishing beach's west end; 15 beached and 7 moored fishing boats (prop
`BOAT`: not solid); umbrella pines and cypresses on the headland's slope. Both are places
(HUD, `--at torre`, `--at camping`): Torre Selichente's station set east of the way in so
the west-facing start has the drive 70 m ahead; the camping has its own start pose
(`Place::start`, an optional section after the roughness in the scene file, so files
without it still read): on its lane above the pitches, facing down to them. Gravel
streets (OSM `surface=gravel|compacted|...`, ribbon surface class `surf::GRAVEL`) are the
ground cover's gravel to the car and drawn in its colour. The sea over a seabed less than 3 m down is drawn
in a lighter, greener band (its own layer over the sea plane).
Ground more than 3 m under the water is not drawn, the surface hides it: by a lake only in the lake itself,
since the ground beside it may lie lower than its level and be dry, or be the bed of a pond or a lower lake.
From scene bricks the water of a lake whose surface was measured (`join::of_surface`) goes as far as its outline in its level-5 cell,
not as far as the measured ground (`join::coarse`: a level-11 cell without ground has its lakes alone, the land round them is the
panorama's). Its surface is drawn in pieces of 1,024 m at most
(`road_view::LAKE_PIECE`): the corners are lowered for the earth's curvature, and a flat piece of that length sags 2 cm under
the curve, while one of 7 km sags by the metre that the bed lies deep from far, which then stood out of the water.

Squares' outlines are drawn smooth: near an outline the patch's distance field is the
signed distance to the polygon (where it is within 0.8 m of the raster's), and the line
between a square's paving and a street's asphalt is decided at the raster nodes and
follows the cell diagonals. The village tour drives the old centre in legs between its
dead ends (Via Alesa, Via Messina, the castle, Via Turrisi at Via Medici); the lower arm of
Via Turrisi and the Via Medici / Via Turrisi V are hairpins driven, with their turns, by
the street drives (both ways).

Hairpins tighter than the car's turning circle stay as they are: they are real (the
lidar and the orthophoto agree). The loop street's turnaround round its planted island
is paved to the orthophoto's asphalt (a digitised square, `turning area at the end of
the residential street loop`, 207 m2 east and north of the island's tip); the others
(Via Tusa twice, Via Turrisi, Via Messina) are driven the way a driver does it, in a
multi-point turn: the village test driver (`m7-app` `village.rs`) predicts each wheel's
contact on the paving and the body's clearance to walls, buildings and posts along the
arc it is about to drive; where pure pursuit has no free steering it stops and plans a
sequence of reversing and forward arcs
to a pose from which the path is free again, drives each at walking pace and replans
when the car ends a leg more than 0.2 m or 5 degrees off the plan (or a leg makes no
headway for 4 s: a step or a slope it does not climb at walking pace). The plan is a
hybrid A* over the car's poses (the rear axle on a 0.15 m lattice, heading in 5 degree
bins): 0.5 m arcs forwards and backwards at full lock, half lock and straight, each
checked with the body's outline against walls, buildings and posts (0.15 m) and the
wheels against the paving's edge; cost the length (reversing 1.2 times), 2 m per change
of direction; time-boxed to 0.8 s; the older beam search is the fallback. The tightest
turn, Via Tusa downhill round the end of the wall at (9896, 1291) (about 160 degrees in
a 3.0-3.5 m lane), takes five reversing legs. Shaped ground (an embankment's, not the
lidar's) left steeper than 60 degrees within 10 m of a street gets a retaining wall
along the face (`bake/steep.rs`, tops in 1 m lifts; steps of one face at one station
share a wall, faces one beyond the other get one each), and two village retaining walls
whose ends face each other across up to 25 m of high ground beside a street are joined
(the corner of a junction cut into the hill, e.g. Via Padre Pio's start). The faces are
searched beside every street (Via dei Mulini's bank down to the railway's ballast lies
past Cefalù's outline), the joined ends only beside the streets of the village areas and
the spec's named streets; the joined ends, and outside the village areas the faces too,
never within 6 m of a main road's asphalt (its own walls leave their gaps for the drives
off it). In a street junction, where the
blend of the ribbons' design heights rises more than 0.5 m per metre between neighbouring
cells, the patch smooths it over that distance (`junction::JUMP`), except on and within
2 m of a main road's asphalt, whose surface stays as designed.

### The ground's colours by area

A place's file in a set's `overrides/` may give the ground its colours in an area (`area_look.rs`; the form is in
[developing.md](developing.md#how-the-ground-looks-in-an-area), the reasons in
[the note](superpowers/specs/2026-12-29-ground-look-design.md)). Elsewhere the ground has the code's colours, to the bit.

- *What an area colours*: the kinds of ground (`cover_rgb`'s table, but for the sea's bed), the green of slopes (`HILL_GREEN`), the bare
  earth of steep ground (`STEEP_EARTH`), and with `rock` the bare ground over the tree line. Near, from the middle and from far; the grass of an
  island between ribbons too. Not roads, paved squares, verges, walls or trees, whose colours are their own.
- *Seen only.* What a colour decides goes by the code's own: how much of a hillside a face is, a beach's wet band, the terraces. Grip and
  soil go by the kind.
- *How much of it*: none at the outline, all `fade_m` inside, by the shading's own smooth step; 40 m where a file says none, at most 2 km
  (our choices). Of areas over each other the smaller is laid on last. A distant node is asked at its own place for all of its footprint.
- *The edge is as fine as the ground's triangles*: 2 to 32 m near, 64 m from the middle, 256 m from far. So with `fade_m: 0` it is stepped.
- *An outline's side is straight in the metres of its region*, a great circle on the earth. The check for sides that cross takes them straight in degrees:
  in the middle of a side of 15 km from west to east the two lie some 4 m apart (an estimate).
- *Near the outline alone the sides are asked.* A grid of at most 256 by 256 squares, 40 m or more each (our choices), lies over each area: most squares are
  all out or all in, the others list the few sides that count there. The colours are those of a walk along the whole outline, to the bit
  (`the_grid_gives_what_the_whole_outline_gives`).
- *The Busa* (`assets/overrides/ours/busa.ron`): three colours that no season changes, by eye from the contributor's photographs of December 2026, in a box round
  its bricks (our choice). The greens stay the code's. No photograph is in the repository.

  | | the code's | the Busa's | held against |
  |---|---|---|---|
  | `rock` | `807D75` | `BEBCB4` | 24 December, 11:20 and 11:25: the cliff over Linfano in the sun, the cliffs of the valley's west side |
  | `steep` | `8F8575` | `B9B5AA` | the same; the castle rock on 24 and 26 December |
  | `paved` | `9E9C94` | `7C7875` | 26 December, 12:43 to 12:52: the old town's lanes, porphyry setts from wall to wall |

  The rock was set beside the photographs from the same place and hour, in two rounds. The paving was judged beside the game's own setts more than beside the
  photographs: the lanes lie in the shade at that hour.
- *What it costs* (29 December 2026, Apple M5 Max, macOS 27.2.1, a build with `codegen-units=16`, nothing else run through the queue; `what_an_area_costs`: every picture of Arco's brick
  one after the other on one thread, the mean of three rounds taken in turn):

  | | the brick's pictures, `low` [ms] | `high` [ms] | a middle object [ms] | a far one [ms] | made once [ms] | kept [kB] |
  |---|---:|---:|---:|---:|---:|---:|
  | no area | 12,019 | 16,052 | 19 | 90 | | |
  | the Busa's, 4 corners | 12,297 (+2.3 %) | 16,447 (+2.5 %) | 21 | 87 | 0.3 | 594 |
  | 4,096 corners, far round the brick | 12,243 (+1.9 %) | 16,505 (+2.8 %) | 21 | 90 | 1.9 | 615 |
  | 4,096 corners, to and fro through it | 12,353 (+2.8 %) | 16,553 (+3.1 %) | 20 | 88 | 6.3 | 1,206 |

  Without the grid the second had taken 169 % more on `low` and 286 % on `high`. The triangles are the same in all four (7,902,245 and 17,527,011). A brick is joined without asking for an area. Peak
  memory at Arco, two runs each at 1280x720: `high` 8.6 and 8.3 GB without the file, 8.3 and 8.0 with it; `low` 4.2 and 4.8 without, 4.9 and 4.8 with: no
  difference beyond that between two runs. The pictures drawn are the same meshes in other colours, so no frame rate was taken.
- *A colour saved while the game runs* (`how_long_a_saved_colour_takes`, the same day and machine, one run, the car standing at Arco) shows under the car after 0.9 s on `low` and 1.6 s on `high`, on all of the near
  ground after 6.2 and 4.6 s, and from far after 1.3 s, with up to a second more until the change is seen. Until then the old colour stays: nothing shown goes before its
  successor is there.

### The beds of steep rock

Where a place's file gives an area beds, ground steeper than 60 degrees, measured over 6 m, is drawn in them, all of the look from 68 (`rock_faces.rs`; the settings are in
[developing.md](developing.md#the-beds-of-steep-rock), the reasons in [the note](superpowers/specs/2026-12-31-rock-faces-design.md)). Drawing alone: what a car
drives on, where trees and landmarks stand and what the join does are as they were. A crag too low to keep that slope over 6 m stays smooth. Steep ground that no file names is drawn as all other.

- *Rows.* A steep triangle is cut where the beds' lines cross it. A bed is a face and the ledge over it. A line's height is worked out at each node from the
  node's place alone and runs straight between two, so every triangle, chunk and brick that shares an edge cuts it at the same points.
- *The lines* wander by some 8 m along a face, lie aslant where an area says so, pinch out here and there, and are jittered up and down in small teeth and in
  blocks some 9 m wide. How far is held at knots of height three times its size apart, so that no line passes another.
- *The push.* A row stands up to 0.72 m out of the ground or in it: a bed leans out to its top, its ledge goes back in. None where the ground's triangles would
  part: at a node where pieces of different resolution meet, by a wall that cuts them, near a tunnel's mouth, and along an area's outline, where its beds meet another area's or plain rock. Within 2 m of a
  road's formation there is no rock, from 5 m on all of it.
- *Tones*: pale, ochre and grey laid over the ground's own colour, darker ledges, streaks down the face. Each is a share of the steep ground's colour there (`steep` of an area, else
  the code's), so brown rock has brown beds; over the Busa's they are the photographs' own.
- *Skirts.* Under a pushed edge a skirt hangs 1.5 m inside the rock, farther than from the outmost row to the inmost, and is joined to the edge. It sinks as the ground behind the edge does, so
  that it stays under a cliff's top that falls away (`no_skirt_stands_over_a_top_that_falls_away`; `how_far_a_skirt_stands_over_real_ground` measures a set's bricks). Hung from the edge it stood before the beds
  pushed in below it, a dark slit up the face at the chunks' borders. Between two pieces of one resolution there is none: both end on the same points.
- *The Busa* (`assets/overrides/open/busa-rock.ron`, in `open/` as its outlines were led by the measured heights): the cliff over Linfano has the default settings, lying 3 degrees aslant; the castle rock has no thick beds, a slant of 33
  degrees and stronger jitter. The first outline is a box on the valley's floor. The second has to cross the ridge to the next cliff, where a short seam shows and the log says so.
- *Along an area's outline* the lines break off in an upright seam, against another area's beds or plain rock, as beds do not fade. An outline is best drawn over ground that is not steep.
- *Where*: in the full ground of `medium` and `high`. On `low` nothing, round the car neither (above, "Near and mid bricks"). From far the ground is as it was.
- *No sky between two triangles.* Where one is cut in rows, the one beside it takes the same points on their common side, though it is no rock itself, and so do the parts of one that a
  wall cuts. A point lies a hair off a straight side otherwise, and single pixels of what is behind come and go there as the camera moves (`the_cliff_has_no_hole` holds
  every side, point for point). It is not so along an area's outline and at a wall's two ends, which had it before. Assumed: a brick builds every square of
  250 m that comes within 0.72 m of its cells; it builds those that meet their box.
- *What it costs* (1 January 2027, `what_a_bricks_pictures_cost`, a brick's pictures with the repository's files): the brick north of Arco (45.925, 10.886), drawn in full, has 20,147,742 triangles, 10,120,057 of them the ground's,
  and 20,096,137 without `busa-rock.ron` (+0.3 %), kept in 317 MB for 314; the valley at Arco (45.919, 10.885) 28,582,432 for 28,444,985 (+0.5 %), 623 MB for 613; the coast at Cefalù (38.036, 14.024) 13,819,350 both ways, as no file
  names a rock there. The times were not measured anew.
- *What beds on every cliff cost*, which the game drew before only named rock had them, and so a measure of what naming more can come to (31 December 2026, Apple M5 Max, macOS 27.2.1, a build with `codegen-units=16`, nothing else run through the queue; `what_a_bricks_pictures_cost`: a brick's
  pictures one after the other on one thread, the mean of three rounds; before and after are two runs). `medium` and `high` draw the full ground. `low` has the same triangles as before. The triangles are
  all that is drawn in the brick, houses and trees too. They were counted on an earlier version, so these totals are not to be compared with the ones above:

  | a brick, drawn in full | triangles before | with the rows | built before [s] | with the rows [s] | kept before [MB] | with the rows [MB] |
  |---|---:|---:|---:|---:|---:|---:|
  | north of Arco (45.925, 10.886), the most rock | 20,078,785 | 21,630,648 (+7.7 %) | 7.34 | 9.31 (+27 %) | 313 | 414 (+32 %) |
  | the valley at Arco (45.919, 10.885) | 28,367,276 | 28,652,593 (+1.0 %) | 15.96 | 16.76 (+5 %) | 609 | 629 (+3 %) |
  | the coast at Cefalù (38.036, 14.024) | 13,775,209 | 13,905,705 (+0.9 %) | 9.82 | 9.93 (+1 %) | 371 | 380 (+2 %) |

  The memory is that of the pictures as they are kept, for as long as their tile is among the last 32 built (`CHUNKS_HELD`), for a whole brick; a car has some 60 cells round it, of
  one brick or of several. It grows more than the triangles do: one of the plain ground is a number and a colour in its piece's record, a row a triangle of 51 bytes. All three
  bricks were measured with the default settings on all of their steep ground.
- *The frame rate*, with beds on every cliff, offscreen at 1920x1080 on the same machine, three still views (the castle rock from 400 m, the cliff over Linfano from the road, the foot of the castle rock), two
  runs each, in turn: 85 to 95 frames a second on `high` where it was 87 to 113, 115 to 123 on `medium` where it was 120 to 127. Worked out from the frames between two
  lines of the log, the pauses for taking pictures in them; without those a view loses 1 to 6 %, but for one run of the first view that its own repeat did not bear out.
- *Where the full ground ends*, 700 m from the car on `medium` and 900 m on `high`, a cliff goes over into the 64 m cells of the ground seen from far: its shape breaks there as before, and
  now its beds end there too. The skirt inside the rock is joined to the edge, so no slot opens.
- *Every figure of the look is by eye*, from two photographs of the contributor's of December 2026: the cliff over Linfano seen from the road, and the castle rock seen from the
  river. No photograph is in the repository.

### The kind of ground by area

A place's file may also say what kind of ground lies in an area (`join/kinds.rs`; the form is in
[developing.md](developing.md#how-the-ground-looks-in-an-area)). The area is one more piece of the map's land, on top of the others, and the join's own
rules make the rest of it. Without one every brick is as it was, to the bit.

- *Paving* is a square of the junctions' plan wherever it lies, with the asphalt's grip, 1.0, where the kind `paved` has 0.9. Its asphalt has the roads'
  colour; the map's squares keep `SQUARE_PAVING`.
- *Its height* is the measured ground's, and beside a road the road's: from the road's edge it goes over to the ground within 5 m by a smooth step (our
  choice: a metre less than a road's points reach). A square of the map stays at the road's level for 6 m and rises to the ground within one: a ledge,
  up to 25 cm high at the coast run's start, in the middle of the start box. The map's squares are left as they are.
- *The forecourt at the coast run's start* (`assets/overrides/ours/lampare-forecourt.ron`) is a rectangle of our own choice, 16.7 m by 14.4 m, round the start box: the map has none, and
  the box stood on sand and grass. No map, no heights and no photograph was drawn from. It adds 280 triangles to the heaviest view on `low` near there
  (744,905, which is over the limit with it and without), and the brick is joined in the same time (1.3 to 1.4 s, three runs each way).

### Landmarks from files

A set's `overrides/` may say that a building of ours stands in a place (`landmarks.rs`, `landmarks_view.rs`; the files' form is in
[developing.md](developing.md#what-stands-in-a-place)). The first is [Arco's castle](../models/landmarks/arco-castle/README.md): keep, summit
tower, ring wall, long wall and palace, 1,476 triangles. It is seen as far as the middle view
reaches, 5,120 m.

- *What a car hits* is the upright shapes of its file: the sides that are the part's outside, and not what lies wholly under the
  ground. Of the castle's 209 pieces 181 stand (the walls' feet reach 2 m and more down). Where the ground is not known, more than 64 m
  outside the brick of a part's foot, a piece stays: better hit than driven through.
- *A shape 40 cm thick or less is one line of its own thickness* (our choice). A post is hit no wider than it is drawn, and at its corners up to 8 cm
  inside. The reason is the cost: eight tables with their stools, 40 cm wide, took a step from 18 to 372 µs while they were four
  sides each, and to 104 µs as lines.
- *What a step costs* (29 December 2026, Apple M5 Max, one run with nothing beside it; a step is 1 ms of the game's time): 19 µs on
  the castle rock without the castle, 32 beside the ring wall, 65 with all five parts put in one place.
- *Scraped along* (la Scheggia at 10 m/s and 5 degrees, at every joint of the walls' shapes, 248 runs): 244 lose nothing to the joint. In
  four the ground is so high that the car leans over the top of a lower stretch, and it knocks once against the end of the
  higher one: at the worst it loses 2.07 m/s, against 1.16 along the same wall without its joints, with a dent of 16 mm, turns 4 degrees
  off the wall and slides on. The band of the test is one and a half times the loss without them and 0.5 m/s (our choice).
- *What it draws on `low`*: the heaviest view within 500 m of Arco holds no part of it, so that figure is as it was (above, "What the
  overrides cost"); all five parts in view are 1,476 triangles at the most. The bricks round it joined in about the same time with and
  without it (the castle's own in 2.65 and 2.52 s, others without a landmark as much apart, one run each).
- *Frame rate* (29 December 2026, Apple M5 Max, macOS 27.2.1, nothing beside it but the load of a test round dying away, load average
  21 at the start and 9 at the end; `--bench 20 --bench-speed 30` down Via del Calvario towards the rock at noon, a 1600x900 window on a
  screen of scale 2, one run each; without: the same set and cypresses, no castle):

  | | `low` without | `low` with | `high` without | `high` with |
  |---|---:|---:|---:|---:|
  | mean [frames/s] | 349 | 347 | 234 | 238 |
  | slowest 1 % [frames/s] | 224 | 225 | 151 | 155 |
  | slowest frame [ms] | 6.8 | 7.2 | 10.5 | 10.9 |
  | mesh draws, the most in a frame, with shadows | 147 | 151 | 451 | 463 |

  The castle does not show in the frame rate. Of the 16.7 ms a frame may take at 60 a second the slowest left 9.5 on `low` and 5.8 on `high`. But each part is a
  mesh of its own, and its four more draws take `low` past its budget of 150 in this view, which is over the limit of triangles
  with or without it (890,000 of 450,000, this set's own).
  Since then the parts whose feet lie in one chunk are one mesh: two for the castle, not five. Counted from the same 30 places every 8 m down that road, without a window, a
  view has 1 to 3 draws fewer with the castle in sight, on `low` and on `high`, and none fewer without; at one place on `low` and two on `high` it had 1 or 2 more. The most of a view
  stays as it was (144 and 211): the busiest has no part of the castle in sight. So this does not bring `low` under its budget by itself.
- *From far* (beyond the near ground: 350 m on `low`, 900 on `high`; `world_bake::Carried`) the parts are drawn in their lighter version, 312 triangles, as part of the
  middle view's ground, shaded flat. On that ground's 64 m cells the crag is a smooth hill some 40 m too low, and the castle hung in the air. So the patches within 64 m of a part, one
  such cell, are on 8 m cells of the brick's measured heights. Their last 28 m beside a coarse patch go over into its ground, and the first 11 of those lie on it, so that no
  edge shows. With 30 m round the parts a coarse patch showed as a cone of smeared crag at the cliff's foot.
  Chosen by the contributor from pictures at 510 to 2,900 m, beside 16 m cells, where part of the palace hung over the cliff, and a surveyed sheet under the castle, whose
  edge showed as a step.
- *What that costs* (29 December 2026, Apple M5 Max, other programs running): Arco's middle object has 50,122 triangles in the place of 36,770. It is made in 20 to 40 ms after 57 to 71 ms
  of reading the heights, on a thread of its own; its mesh is made again on the main thread, when a chunk over it comes or goes, in 0.9 ms (median) both ways. The heaviest view on `low` within
  500 m of Arco does not have it in sight and stays as it was, 1,168,268 triangles in this set.
- *Frame rate with the castle from far and its near parts joined* (30 December 2026, the same drive, main bff1e3a0 against this change with that main in it, one run each, load average 28 at the
  start and 11 at the end):

  | | `low` main | `low` this | `high` main | `high` this |
  |---|---:|---:|---:|---:|
  | mean [frames/s] | 120.0 | 119.9 | 76.0 | 76.2 |
  | slowest 1 % [frames/s] | 85 | 83 | 56 | 55 |
  | slowest frame [ms] | 18.4 | 17.2 | 20.7 | 24.8 |
  | main thread, mean [ms] | 3.5 | 3.5 | 6.2 | 5.8 |
  | mesh draws, the most in a frame, with shadows | 150 | 151 | 463 | 456 |

  No difference between the two shows. But both ran at about a third of the rates of the day before, and why was not found: `low` stood at 120 a second, which may be a limit of the screen's
  and hide a difference, and `high` had its slowest frames under 60 a second, on main as with this change. These are figures to compare the two by, not of what the machine can do.
- *The feet from far* stand on the measured ground: at Arco as near by to 2 cm, but for the long wall, which stands 14 cm lower. Where the survey has a hole they stand on the
  coarser model's, by the near ground's own rule (`join::height_of`): the hill of the coast's steel pyramid has none measured within 10 m of it. Looked at there at 2, 3 and 4.5 km.
- *Trees*: the castle keeps its shapes' outlines clear. A few low bushes stand inside the ring, no tree, so its file has no `plan`.

### Parked vehicles (`vehicle_kinds.rs`, `parking.rs`, drawn by `vehicles.rs` and `parking_view.rs`)

The real roads get static parked vehicles without a new bake: `parking::place`
derives them from each brick when it is joined. Every choice is drawn from a hash of the spot's own place and looks no further
than a scene brick's margin (32 m), so a brick placed from its own cut of the map and the
whole scene put the same vehicles in the same places. (Vehicles also keep clear of each
other, so a chain of close spots could carry a difference in from beyond the margin; none
does in the bakes for scene pack 6, which a test counts.)

- *Where.* (1) Every village street, each side on its own: a spot every 7 m of the street's
  stations, half of them tried (`STREET_STEP`, `STREET_CHANCE`). (2) The other roads where
  they run through built-up ground (two buildings or more within 28 m, `BUILT_UP`, `NEAR`):
  a spot every 9 m, 35 % of them tried. (3) Paved ground cover (squares, quays, car parks)
  in built-up ground: 6 % of its 4 m cells are tried, the vehicle along the nearest wall or
  building edge (at least 7 m long, within 6 m) 0.55 m off it. (4) The marked rows
  beside the scene's file (`rows`, `NAME.parking.json`). (5) Lay-bys of the open main road: a spot every 12 m, 3 %
  of them tried (`LAYBY_STEP`, `LAYBY_CHANCE`). The steps and chances are choices, set for about as many
  vehicles as the scenes had before.
- *Kerbside geometry.* The outer side `KERB_GAP` (0.3 m) inside the formation edge
  (asphalt + verge or kerbed pavement), checked over the vehicle's length plus 1 m. The
  inner side must stay outside the driven lane: on roads with painted edges outside the
  edge line (+0.15 m), on a street outside the band the street drives use (the lane's
  offset from the asphalt's middle, `0.25 w` up to 1.3 m on streets 5.2 m and wider, plus
  1.25 m for the car's half width and margin); the carriageway left beside it at least
  3.0 m one-way / 5.0 m two-way; not within a structure (bridge, tunnel) or 15 m of one, no
  tight bend (0.2 rad over the length plus 12 m on a street, 0.3 on a road). Noses with the
  traffic on their side (right-hand traffic; a one-way street's direction), 15 % (10 %)
  the other way, ±3 degrees of yaw jitter; the first kind tried is drawn by the shares in the cars' files (`parked: (roadside: (share: ...))`; il Bus 0.24, la Paciosa 0.26, la Lepre
  0.17, la Codamozza 0.16, il Camoscio 0.05,
  la Piera 0.12) and gives way to shorter kinds where it does not
  fit (`instead`); a longer vehicle keeps la Piera's rear end and reaches forward; all
  four wheel contacts lie within 2.5 cm of the vehicle's plane. Each kind's figures are the `parked` block of its
  `car.ron` (`vehicle_kinds::spec`), from which the collider, `axles` and slot length are derived, and to which
  its model is held; `--show-vehicle
  KIND[,COLOUR[,body]]` stands one beside the car in the lot. Il Camoscio
  (`camoscio`) has the size of his dimension sheet; his first body
  was fitted by measurement to a four-view drawing
  of the later series (wheelbase and tracks from the sheet): 2.17 m wheelbase, 1.254 / 1.258 m tracks,
  145/80 R13 tyres, 0.18 m under the body. La Peperina (`peperina`) is a
  five-door supermini of about 2000 in club racing trim, on the road car's published
  width and wheelbase (1.634 m, 2.446 m) and, for the rest, measured from one
  three-quarter view whose camera was recovered from the two near wheels. Its length,
  height and tracks as drawn (3.828 m, 1.320 m, 1.429 / 1.384 m) are the body's own: the
  database gives 3.823 m, 1.397 m and 1.434 / 1.378 m (the physics uses those); length and
  tracks are within 6 mm, and the 77 mm lower roof is the race stance, 40 mm lowered on
  wheels about 30 mm smaller. The view gives white 13-inch wheels in slicks (0.50 m) close
  under the arches. Her file, the driven car's, has a cabin of its own and one livery; its body is 1.664 m
  wide over the arches, 3 cm more than her figure (`models/cars/peperina/README.md`). It is
  a racing car: `--show-vehicle` shows it, but its file gives it no share of
  the roadside.
- *Never.* On a motorway, by the map's type of the road (`Road::motorway`): nobody parks there but in a rest area.
  On a slip road or any other link between two roads (`RoadKind::Link`; a choice). Within 12 m of a junction node (a road's end on another road's formation);
  within 6 m beyond the half width of a railway bridge, viaduct or portal (scenery), 7 m of
  the railway, 15 m of a level crossing's box, 4 m of a minor road or 10 m of its ends
  (entrances); on a structure level; on another road's formation or within 1 m of it (side
  road mouths), and from a square within 4 m of any road; within 0.25 m (plus the item's
  radius) of a wall of any kind (kerbed pavement slabs and terraces included), a building
  edge, a shelter post, a guard rail or barrier, a tree (0.8 m, bushes and reeds 1.2 m), a
  sign (0.5 m) or a boat (3.5 m), or inside a building; within 0.5 m of another vehicle.
- *Ground.* The heights of the four wheel contacts (`VehicleKind::axles`) on the physics
  surface give a plane: the vehicle stands on it (pitch and roll with the grade and
  crossfall, half on a kerb where a pavement is narrow), rejected when the grade along and
  across together passes `MAX_GRADE` (12 %), when the ground anywhere under the footprint
  rises 0.14 m above the plane or falls 0.35 m below it, or near the sea.
- *Drawing.* The chunk builder (`road_view::build_chunk` -> `parking_view::draw`) appends the
  vehicles whose centre lies in the chunk, transformed, to two layers that are their own
  draw groups with their own materials (15: painted body, roughness 0.5; 16: glass, glossy),
  range 350 m like the props (x0.7 on `medium`). On `low` each vehicle is its body with its
  glass, opaque and dark (`vehicles::LOW_GLASS`), in the buildings' group instead
  (`parking_view::append_low`), drawn to that group's range: no draw call of its own, about
  1 490 triangles a car (the lot's 56: 83 499, an average over its kinds) (two boxes, 24 triangles, until 2026-12-19; flat lighting on `low`
  makes the paint's and the glass's own materials add nothing there).
- *Contact.* `Layout::road_scene` adds a `vehicle_kinds::obstacle` per vehicle (the box of its
  footprint at its heading, `Shape::Turned`, `ObstacleKind::ParkedCar`) to the scene's obstacle set, which like the
  walls and rails covers the whole scene (the obstacle grid makes that cheap); the game,
  the village drives and the tour use it, so a test drive that touched a parked vehicle
  fails.
- *Counts.* 1,677 on the coast and the Busa with the sizes of 30 December 2026. By street, of the 1,676 of
  28 December: 963 on paved ground, 385 on
  two-way streets, 314 on one-way ones, 14 on the open main road. 323 of them stand on streets of just
  5 m, the width a two-way street has where the map gives neither width nor lanes: smoothing leaves an even width as it is, to the
  last bit (`join/laid.rs`, `smooth_widths`), or `CLEAR_TWOWAY` would turn those streets down.
  `parked_vehicles_clear_of_lanes_walls_and_each_other` checks the whole scene against the
  roads, the layout's walls and buildings and each other, and the count.

### A parked car that is hit (`m7_physics::standing`, `pushed.rs`, `pushed_view.rs`)

A parked vehicle is an obstacle until a car touches it, then a body that the contact pushes.

- *The body* (`Slider`). It slides and turns on the ground: two places and a heading. Its height and its
  tilt are those of the ground under its four wheels. It has no springs and does not roll or
  pitch by itself, so it never tips over (a choice: at the heights a car hits, a parked car slides
  before it lifts a wheel; a hit high on a van is where this is least true).
- *Its figures.* La Piera, la Paciosa, il Camoscio, la Peperina, la Lepre and la Codamozza: mass, middle of mass, yaw inertia,
  handbrake and tyres of their own `physics`, without the driver. Il Bus
  has none and says his in `standing` in his `car.ron`: the kerb mass is published, how it
  lies on the axles, the yaw inertia, the handbrake's torque and the tyre are estimates, each with its basis
  beside it.

  | Vehicle | Mass [kg] | On the front axle | Yaw inertia [kg m²] | of m·a·b |
  | --- | --- | --- | --- | --- |
  | la Piera | 520 | 0.38 | 534 | 1.29 |
  | il Camoscio | 741 | 0.58 | 938 | 1.10 |
  | la Lepre | 783 | 0.59 | 1202 | 1.06 |
  | la Codamozza | 795 | 0.59 | 943 | 1.05 |
  | la Peperina | 931 | 0.62 | 1334 | 1.02 |
  | il Bus | 1073 | 0.42 | 2390 | 1.59 |
  | la Paciosa | 1130 | 0.56 | 1935 | 1.04 |

- *The tyres.* Each wheel's force comes from its own load (with the shift under the body's
  acceleration), the car's tyre and the ground's friction. The handbrake holds the wheels of its axle up to its
  torque, the others roll along the car and grip across it; no gear is engaged (a choice).
  At a standstill the tyres hold like springs, so it stays on a slope: on 10 degrees it settles
  under 2 mm as it is set down and moves less than 0.1 mm in the next 20 s
  (`tests/standing.rs`). Pushed along at 5 m/s it slides or rolls 3.0-4.1 m, pushed sideways 1.5-1.75 m, both
  measured within 1 % of the hand calculation (held to 8 % along, 12 % sideways).
- *A kerb* costs a wheel the work of lifting its load: with the handbrake off la Piera's front wheels need 0.94 m/s by hand for
  one of 12 cm; she stops before it at 0.9 times that speed and mounts it at 1.25 times.
- *The contact* is the one of the driven car ("Force law" above), with the parked car's face
  in series: its crush and the driven car's are solved together, as a rail's deflection is, and the speed
  between the two bodies counts. The parked car has the plateaus of la Scheggia's
  body, the only ones there are (`contact::K_CAR`, `car_plateau`; an estimate for a steel shell). What pushes one car pushes the
  other, at the same point. Against walls, rails and other parked cars it runs the same code with
  its own crush and its own energy account; two parked cars that touch are one contact, not two.
  A street's parked car is met as the box of its length and width, turned to its heading, as the lot's are. Until now it had
  round ends of half its width, so a corner stands out 0.27 m (la Piera) to 0.36 m (il Bus) further, nearer the drawn
  body: 5 cm in from the side that ends up to 0.20 m short of the box, and the round end was 0.41 to 0.57 m short.
  A graze costs more for it. Worked out with la Scheggia coasting past at 10 m/s, the parked car parallel to her, on
  flat ground, both shapes with today's contact: overlapping il Bus's side by 5 cm she went on at 7.8 m/s, and is
  stopped now; la Piera's, 7.6 and now 4.5 m/s. Overlapping by 30 cm the round end stopped her too; now la Piera is pushed
  along and she keeps 5.1 m/s. Not driven on a real street.
  What stops her is the front of her wheel corner: a face pushes back with its whole strength however little of its width
  is met, so the end of a fixed box takes the same 5,150 N s from her at 5 cm as at 15 cm, and the corner lets go only when
  its 0.6 m along the car are used up (see *Limits*).
  Held by the tests of `pushed.rs`: on ice the momentum of the two
  is kept (measured within 0.5 %, held to 3 %) and their energy only falls, at 2, 8 and 20 m/s into the side,
  the tail and a corner; between a car and a wall nothing is gained; a row of three passes the push on.
- *Its place in the layout.* The obstacle keeps its number and its shape moves with it
  (`Layout::moved`), so whoever asks what stands where finds it. It sleeps after 0.4 s slower than
  0.02 m/s, together with the parked cars it leans on, and costs nothing asleep. Where the ground in memory ends, it stops.
- *Its cost* (an M-series Mac with nothing else running, on a flat plane: a street's ground takes longer to look up, not
  measured). A tick of 1 ms takes 20.3 us with none sliding, 20.6 with one, 22.0 with five apart and 35.4 with
  five pushed bumper to bumper, the last 0.25 ms more in a frame at 60 a second (`what_sliding_cars_cost`).
- *Limits.* A graze is as hard as a full hit on the same face: the push does not go by the width that is met. One that
  did would soften a light graze, on walls and rails too, for every car.
  Soft ground holds a parked car by its friction alone: it does not sink in or plough. Cones do not feel one that slides. The crush does not show on either car.
  The vehicle of `--show-vehicle` stands fixed. Off a vertical drop with no wall at its edge a car does not
  fall: the drop is a steep slope to it, whose height becomes speed along the ground.
- *Drawn.* A parked car is merged into its place's mesh. The first time it moves it gets a drawing of its own (two
  draw calls), and its triangles are blanked where they lie on the graphics card: their corners all become one
  point. No place's mesh is built or uploaded again. While none has moved
  nothing is drawn or loaded differently, but for the search of each mesh for its cars as a chunk is read
  (`pushed_view::holds`, on the reading thread).

### Long routes, panorama, streaming

*Before the bricks: the streamer, the far field and the baked panorama told of here drew the old scene files and are gone.
How the world is drawn today is in the header of `m7-app/src/world_view.rs`.*

- **Hole detector (`M7_HOLE_CHECK`, `7m --shots`, example `hole_count`).**
  `M7_HOLE_CHECK=1` draws nothing-below-the-horizon in magenta: the clear colour and the
  sky dome's skirt under the horizon, and the sea plane only over cells within 0.5 m of
  the sea (32 m cells over the scene's grid; under land the plane showed through every
  hole as water). The main camera has no tone mapping then, so the flags come out pure. (Until
  December 2026 `=2` also drew every chunk mesh's back faces in yellow; the figures below
  are from it.) `7m --shots FILE` takes many
  screenshots in one run (lines `OUT AT CAMERA [YAW,PITCH,DIST]`, CAMERA `chase`, `top`,
  `high`, `orbit` or `left` / `right` of the car's heading, or `look EX,EY,EZ,TX,TY,TZ`: a
  fixed camera at a world eye looking at a world target, no easing, the car (placed at AT
  for the streaming) hidden; every shot re-places the chase camera without easing (it had
  lagged behind from the previous shot, often inside a hill); each waits for the streamed
  scene, then `--frames`; no HUD). The survey (a tool since
  removed with the scene files it read) was written with `look`
  cameras only, placed from scene data, so every run takes the same pictures: every eye
  at least 1.2 m over the ground, road or deck under it, not inside the hill (the ground
  over it unless in a tunnel bore), no lattice vertex 2 m away above it, outside every
  building, wall, scenery deck (and the column under arch viaducts) and the railway's
  clearance, and the first 3 m towards the target clear; failing that, eyes turned about
  the target, higher, nearer or farther are tried in a fixed order (23 railway shots in
  cuttings have none and are left out). It covers the route every 150 m (chase, and 10 m
  either side at 1.5 m over the ground), overviews every 300 m (25 m over the road, the
  hillsides 120 m off), the other roads every 150 m, the town's streets every 40 m,
  every structure's ends from both sides, the railway every 100 m from both sides (9 m
  off, 1.5 m over the ground, looking at the bed) and every scenery deck (viaducts, rail
  girder, arch and street decks) at its middle and ends from both sides (15 m off, from
  the ground under it) and from a road passing beneath: 1763 shots. `hole_count DIR`
  counts the flagged pixels per image, worst first, marking images more than half yellow
  as a camera inside geometry, and the images over the flag thresholds (`--magenta` 50,
  `--yellow` 1000 pixels).
  Found with it (December 2026 pass, 1763 shots: images flagged 1,127 -> 721, yellow
  799,041 -> 188,573): the eaves fascia of a sloped gable end rose to the ridge's
  height on its high side (`house`), a triangle seen from behind over 1,755 roofs (test
  `buildings_show_no_backs`); the railway portal's barrel outside had its points built
  with height and depth swapped, a 9 m slab on end behind 92 portals (the "spikes" beside
  the road at km 12.6; test `portals_follow_the_ground` now also keeps everything behind
  a headwall under the barrel's crown); viaducts had no end faces (`viaduct`); the
  railway's skirts stopped a whole segment short of a deck, the far skirt's back showing
  through the gap: they now run to 5 cm from the deck's reach, closed there by a cross
  wall (`road_view::railway`); terrain triangles over a shallow road tunnel cut through
  its vault (below). Second pass: the earth strip behind a tall wall whose ground falls
  away behind it (a railway deck's abutment) showed its underside past the wall's end
  (now closed by an end face into the ground, `wall_backfill`); where a deck's end runs
  at a skew to the track the skirt's outer line reached the deck before the bed did and
  that whole skirt was left out, the far one showing its back (now shortened to 5 cm from
  the deck, `rail_skirt`); the cross wall where the skirts stop is a 0.1 m slab (deck93,
  rail0, road95). The three 9 m2 faces `buildings_show_no_backs` left on long block 521
  are its foundation skirt, seen only along rays that leave the footprint under the
  ground (the space under the floor): the test no longer counts a back seen from under
  the ground, and allows 60 m2, 80 buildings, 4 m2 on one (now 48 m2 on 64, at most 2.5).

- **Route across ref gaps (`network::bridge_gaps`).** The route's ways are those with
  its `ref`; where the chain breaks (an unnumbered bridge, a town through-road), a greedy
  walk from each loose end follows ways of the same highway class, at every node the one
  with the smallest change of heading (a roundabout ring is followed to the exit closest
  to straight on), until it reaches another piece of the ref; the walked ways join the
  graph and the two ends farthest apart along it (or the nodes nearest the spec's two end
  points) give the route. Each bridged gap is reported. OSM bridge / tunnel tags along the
  route are transferred to stations by projecting the tagged ways on the fitted line.
- **Spatial indexes.** Bake: `SegIndex` (hash grid of polyline segments) for
  nearest-segment queries; the ortho tiles and the coastline (sea side by block signs)
  are indexed too. Run time: `SampleIndex`, 32 m cells of open road samples searched in
  growing rings, for `nearest_on` / `nearest_section` (the HUD, autodrive, `--where`,
  resets); the per-contact surface lookup was already O(1) (8 m cell index).
- **Lidar holes.** Land pixels without lidar are filled with the Copernicus height plus
  the lidar - Copernicus difference relaxed in from the hole's rim (Jacobi), so the fill
  meets the lidar without a step; without Copernicus, by relaxation alone.
- **Panorama (`bake/panorama.rs`).** Copernicus GLO-30 tiles (deflate with the
  floating-point predictor, PixelIsPoint) are read for the scene's bounding box +-32 km
  and shifted by the median lidar - Copernicus difference over the scene's land (-0.43 m for
  tusa-cefalu, -1.51 m for the Busa; the canopy bias of a surface model is not removed):
  measured once on the whole scene and written in its spec (`Spec::pano_offset`), so a bake
  of a part has the same far ground. The
  baked panorama is a 60 m height field: inside the lidar grid the lidar (mean of 5
  samples), outside Copernicus, blended over 600 m.
- **Streaming (`m7-app/src/stream.rs`).** 256 m chunks, built by 3 worker threads (every
  generator filtered to items anchored in the chunk, vertices relative to the chunk's
  corner), at most 6 in flight, nearest first, spawned at most 3 per frame; loaded within
  900 m of the car (requests ordered by distance from the point 4 s ahead), dropped
  beyond 1150 m. A chunk's terrain is made of 32 m pieces on the absolute 32 m grid, so it
  tiles the chunk's square exactly (inside the grid snapped in to 64 m). The far field is
  one mesh around the car (64 m cells to 5 km, 256 m cells to 32 km, aligned to the chunk
  grid) rebuilt on a worker when the set of shown chunks changes, with exactly those
  chunks cut out; a far cell next to a cut-out copies the chunk terrain's edge vertices
  (same positions and height function, fanned from the cell centre: no T-junction, no
  step) and hangs a 20 m skirt under it. Far vertex colours come from the near terrain's
  palette (land cover blended between cells, averaged over the vertex footprint, slope
  and height), and both use one material. A new chunk becomes visible, and a dropped one
  disappears, in the same frame as the far mesh with the matching hole, so near and far
  never overlap or leave a gap (`stream::Plan`; tests in `stream_tests.rs` check the
  coverage, the seam heights and 200 km/h streaming with measured build times). Heights: the scene grid inside it, the panorama outside, land lowered by
  d^2 / 2R (R = 6371 km / (1 - 0.13), refraction) but never below the sea plane, which is
  flat (+-60 km). Fog: exponential, density 5.5e-5 per metre (about 2 % at 400 m, 20 % at
  4 km, 80 % at 30 km), in the sky's horizon colour; the parking lot keeps linear fog
  (160 to 520 m) in the same colour. The top-down camera thins it with its height.
- **Sky (`m7-app/src/world.rs`).** An unlit, fog-free dome (90 km radius, 17 rings dense
  near the horizon, 32 segments, one draw for each view) centred on its view's camera
  every frame, vertex coloured by elevation: pale and a little warm at the horizon (a faint warm haze line
  in the first degree), mid blue at about 17 degrees, deep blue at the zenith. The clear
  colour and the fog are the horizon colour, so the far field, the sea and the dome meet
  without a seam on every preset.
- **Masonry, verges, asphalt (`scenery_view::masonry`, `road_view::verge_detail`).** On
  `medium` and `high` the open faces of retaining, free, terrace and parapet walls are
  coursed masonry built at mesh time: courses 0.42-0.58 m, blocks about 1.5 m with
  staggered, slightly wandering joints, three nearby stone tones and a little brightness
  jitter, all from a hash of the wall, course and block (the same on every build); a
  greyer top course under the coping and darker damp stone over the lowest 0.9 m (vertex
  colours). They are their own layer (`LAYER_MASONRY`, visibility 220 m, no shadow); the
  plain face 2 cm behind them casts the shadow and shows beyond. A retaining wall's earth
  side stays plain. The terrain behind every retaining wall (not only village street
  walls) is pulled down to its foot within `WALL_REACH` and covered by the backfill strip,
  so no 2 m terrain triangle rises in front of a face; on `low` only the village walls do
  this, as before. Beside every road with room (no bridge, tunnel, wall, kerb, junction,
  paved ground or beach) `verge_detail` adds view-only dry grass tufts (five two-sided
  blades, lit with upward normals), small shrubs under 0.4 m and, on the main road where
  there is no guard rail, white delineator posts every 50 m with red / white reflectors;
  layer `LAYER_VERGE` (visibility 160 m, no shadow, none on `low`). Like the signs and
  milestones they are not contacts. The asphalt gets resurfacing stretches (about half
  the 40-90 m stretches 4-8 % darker or lighter) and a faint darker band down each lane's
  middle, by vertex colour only.
- **Camera clearance (`camera::unblocked`).** The orbit camera checks the line from the
  car to its position every 0.2 m against the terrain (`height_near`) and the scene's
  walls and buildings (the contact obstacle grid); if blocked it is raised in 7 degree
  steps until 60 % of the distance is clear, else pulled in to the clearest line. The
  chase camera is only pulled in (its eased state is untouched). In a screenshot run the
  mouse does not move the camera.
- **Render origin (`m7-app/src/origin.rs`).** Physics stays in f64 world coordinates.
  Everything drawn is relative to a render origin (x, z) that moves, in 256 m steps,
  when the car shown (live or replayed) is 1024 m from it; in that frame all rebased root entities (chunks, far
  field, sea, smoke) and the chase camera's state are shifted by the same exact amount.
  The replay buffer's chassis positions and the skid marks are kept in world coordinates
  (f64) and placed at (world - origin) when drawn (the skid mesh is rebuilt, the replayed
  car re-derived), so scrubbing back across a rebase shows them exactly where the live
  car was. Car, links, telemetry and replay go through `origin::to_render`. Static
  geometry is f32 world coordinates made chunk-relative: quantised to f32 world steps (at
  most 2 mm at 16 km). In the parking lot the origin stays at (0, 0) (`origin::target`):
  the lot's world is drawn in world coordinates and not shifted, and everything there
  lies within about 600 m of the centre. The origin has no height. A chunk of the world has one of its
  own: its entity stands at the 64 m step nearest the middle of its heights (`world_view::centre`), because Bevy's
  shader fades a mesh by the camera's distance to where the entity stands, though the culling before it measures
  to the mesh's box. At sea level, as they stood before, the houses of a village faded out with its
  height above the sea.
