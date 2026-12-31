# La Tozza: a short, wide hatchback with its engine behind the seats

Design note, 29 December 2026. Key `tozza`.

## The version

The first road version, built from 1980 to 1982: four cylinders in line, 1397 cc, one turbocharger with charge air cooling, 160 PS at
6000 rpm; engine lengthways behind two seats, five-speed gearbox behind it, rear drive, open differential; wishbones all round, torsion
bars in front and coils behind; steel shell with aluminium doors, roof and tailgate, plastic wings and bumpers; 970 kg. It is the version
with the best data: a data sheet gives weights by axle, suspension, steering, gears, brakes and tyres.

Everything is of this version: engine, frame, suspension, gearbox, brakes, tyres and weight.

The name: searched on 29 December 2026 in Italian and English as a car, a maker and a nickname; nothing found.

## The car's frame

Metres, chassis axes: X forward, Y up, Z right; origin on the ground, halfway between the axles, on the centreline.
"Form" is the international homologation form of the type, valid from September 1980, its handwritten corrections counted; "sheet" a
data sheet copied out on an enthusiasts' forum, laid out like a maker's, the page not saying whose it is; "handbook" the owner's handbook of the later version of the same type,
translated on another forum and used beside the sheet; "database" enthusiasts' data pages. The form's figures take the place of estimates
and of database figures.

| What | Value | Basis |
|---|---|---|
| Wheelbase | 2.430 | form, both sides; four databases agree |
| Track, front / rear | 1.346 / 1.474 | form; two databases agree |
| Overhang, front / rear | 0.584 / 0.650 | form; with the wheelbase they make its length to the millimetre |
| Length | 3.664, without bumpers 3.518 | form; nose at X +1.799, tail at -1.865 |
| Width | 1.576 at the front axle, 1.746 at the rear | form; 1.752 in databases |
| Height | 1.328 | form; 1.323 in three databases |
| Ground clearance | 0.150 without driver, 0.136 in front and 0.140 behind with the driver | under the rails at the arms' pivots, front and rear: form, its load not said and taken as without driver, the tank full; the handbook's checking height gives 0.136 |
| Sill covers' lower edge | 0.174 without driver, 0.162 with the driver | measured on two drawings |
| Front wheels' centres | X +1.215, Y 0.256, Z ±0.673 | wheelbase, track; height: the radius less an estimated sag of 18.6 mm |
| Rear wheels' centres | X -1.215, Y 0.285, Z ±0.737 | the same, 18.2 mm |
| Front tyre, 190/55 R340 | radius 0.2745, width 0.190 | size: sheet, handbook; 170 + 0.55 x 190 mm; 550 across and 191 wide in a maker's table |
| Rear tyre, 220/55 R365 | radius 0.3035, width 0.220 | the same; 182.5 + 0.55 x 220 mm; 607 and 218 |
| Wheels | 135 x 340 mm in front, 195 x 365 behind, four nuts | form, sheet, handbook; 5.26 and 6.30 kg bare (form); offsets 3.5 and 15 mm (sheet) |
| Discs | 260 by 20 mm, ventilated, all four; one 54 mm piston in a floating caliper | form |
| Wheels' lean, without driver | front 0 to 0.5 degrees in at the top, rear 2.4 | sheet, handbook |
| Steering wheel | 0.330 across, 3.2 turns from lock to lock | sheet |
| Turning circle | 10.4 between kerbs, 10.9 between walls | sheet, handbook, club page |
| Seats | middles 0.60 apart, 0.97 from the cushion up to the roof | form |
| Driver's eye, on the left | (-0.20, 1.07, -0.30) | the model's, from the estimate below |

The eye: half the seats' distance to the left; the roof's lining is taken 40 mm under the outside, at 1.288, and the eye 0.22 under it;
the hip is the model's, at X -0.15 and 0.43 up, and the eye 0.05 behind it. The driver's weight has its middle 0.10 ahead of the hip and
0.19 above it (estimate).

What stands where, for the model:

- Seats: 2. Behind them, inside a carpeted cover, the engine, lengthways ahead of the rear axle; the gearbox reaches behind the axle.
- Fuel: 93 l (sheet; 95 in the form) in two tanks low under and behind the seats. Its middle is at X -0.31: 70 kg of it add 26 kg in front
  and 44 behind, the difference between an empty car of 360 / 540 kg (handbook) and the sheet's car in running order (386 / 584 kg).
- In front: radiator with its electric fan, battery, and the spare wheel, a narrow 14 in steel one for short use, 145 mm wide
  (form; the sheet calls it a front wheel).
- The air inlets ahead of the rear wheels feed the charge air cooler (driver's side) and the oil cooler and brakes (the other side).
- The gear lever's gate: reverse far left and back, first ahead of second, third ahead of fourth, fifth far right and ahead (form).
- The coils stand round the rear dampers, on the upper wishbones; the front dampers on the lower ones.

## The physics

`assets/cars/tozza/car.ron` holds every figure with its basis; `crates/m7-physics/tests/tozza.rs` works out again those derived from others, but for the tyres'
carcass and semi-slick figures.

- The boost comes out of the turbocharger's law in `m7-physics` (turbo.rs). The form gives the wheels, 60.17 and 58.93 mm across, the
  cooler, the pipes' ends and the pressure, 860 mbar within 30 at full load at 6000 rpm. The rotor's inertia, the housing's throat and the
  pipes' length are estimates; the wastegate's bore is read off the form's photograph of the housing, between 20.6 and 25.4 mm.
- The suspension's joints are estimates laid out to the published lean, caster and springing. The form's photographs of both axles,
  scaled on the outer joints, do not speak against them: the lower arms' pivots 0.59 and 0.68 m apart in front and 0.60 behind, 0.60 in the file.
- She fits two tyre sets, her own metric radials and the semi-slicks of the time, and two engines, her own 160 PS and the maker's tuning
  kit with 185.

What she did in her tests (31 December 2026), beside what is published. Each published figure has its kind: a *test* is a magazine's road test as
a later page quotes it, a *claim* the maker's as a magazine of 1980 reports it, a *table* a list that names no source; the sheet's
performance figures are of this last kind. The sprints are the driver's all cars share, from idle, whose changes take 0.84 s.

| What | In the simulation | Published |
|---|---|---|
| Weight in front, ready to drive, without driver | 386.0 of 970 kg | 386 (sheet; an input) |
| Top speed, where her power and the rev limiter meet | 211 km/h | tests 195 and 204; claim 200; tables 210 (sheet), 209, 202 |
| 0-60 mph | 8.0 s; 7.2 to 9.2 with changes of 0.5 to 1.4 s | tests 7.7, 7.1, and 7.7 of a car adapted for export; table 6.9 |
| 0-100 km/h | 8.3 s | no test found; claim 6.90 (to 62 mph); tables 6.4 (sheet), 6.9, 7.6 |
| Quarter mile | 16.1 s at 93 mph | 89 mph (a test, the car adapted for export) |
| Standing 400 m | 16.0 s | claim 15; tables 15.0 (sheet), 15.2 |
| Standing kilometre | 28.6 s | tables 27.8 (sheet), 28.5 |
| With the 185 PS kit; the limiter holds her top speed | 213 km/h; 0-100 km/h in 7.8 s | not found |
| Largest torque | 210 Nm | 210 at 3250 rpm (sheet) |
| Whole boost in steady running | from 2250 rpm | tests: the push begins at about 3000, strong from 3500 to 4000 |
| Boost, to 90 % of its rise at 3000 rpm | 2.1 s | unproven: no figure found |
| Shortest stop from 100 km/h with no wheel locked | 41.2 m | not found |
| Grip on a 40 m circle | 0.88 g | 0.94 (a test) |
| Roll | 3.6 degrees per g | not found |
| Turning circle, over the tyres | 9.7 m | 10.4 between kerbs (sheet) |

Misses: she is slower to 60 mph than the tests with the shared driver, by 0.3 and 0.9 s; the claims and the sheet's times are further off. The
boost comes earlier than the tests felt it, the grip is below its test and the turning circle is too small. No figure was changed for any of this.

**The rear valve.** The sheet says that a valve shares the pressure by the pedal's effort and gives no law. It is worked out as the other cars': whole up to a
cut-in of 28.8 bar, 0.4 of the rise beyond (assumed). The front wheels lock first on every grip tried, from 0.5 to 1.0 of the tyres'.

**A bend on a closed throttle and on the brake.** At 80 km/h on dry tarmac, the steering held still, she keeps her line at up to 0.7 g with no pedal and
with 5 % of it; with 10 % the tail goes from 0.65 g.

### Why the turning circle stays

The rack's travel has its source: 3.2 turns of the steering wheel (sheet) at 17 to 1 (form, sheet) would turn the front wheels 33.9 degrees each way
at one ratio throughout. On her estimated steering arms the wheels turn further, 38.9 degrees inside and 33.2 outside, so part of the miss is those arms'. The travel is not
set from the published circle, and the miss stands. The ratio is
published for the middle of the travel only: a ratio that rises towards the ends, or stops there, would account for the difference;
neither was found.
