# La Grintosa: a turbocharged five-door hatchback with four driven wheels

Design note, 29 December 2026. Key `grintosa`.

The name: searched on 29 December 2026 in Italian and English as a car, a maker and a nickname; nothing found.

## The version

Model year 1992, the wide-track one: four cylinders across the front, 1995 cc, sixteen valves, one turbocharger with charge air cooling,
210 PS, without catalyst; five speeds; four driven wheels through an epicyclic centre differential with a viscous coupling and a
torque-sensing rear differential; struts at all four corners. It is the version with the best data: its factory workshop manual gives
sizes, weights, gears, springs, bars, dampers, brakes, steering, wheel alignment and the engine's curves.

Everything is of this version: engine, frame, suspension, gearbox, brakes, tyres and weight.

## The car's frame

Metres, chassis axes: X forward, Y up, Z right; origin on the ground, halfway between the axles, on the centreline.
"Manual" is the workshop manual, "drawing" a four-view drawing of the first, narrow version read on screen by proportion.

| What | Value | Basis |
|---|---|---|
| Wheelbase | 2.479 | manual |
| Track, front / rear | 1.516 / 1.504 | manual, unladen |
| Overhang, front / rear | 0.762 / 0.657 | manual |
| Length | 3.898 | manual; nose at X +2.0015, tail at -1.8965 |
| Width | 1.767 | manual, over the arches |
| Height | 1.365 | manual, unladen |
| Sill's lower edge | 0.165 | estimate: 0.18 on the drawing, whose car is 15 mm taller |
| Front wheels' centres | X +1.2395, Y 0.2685, Z ±0.758 | wheelbase, track; height: the radius less an estimated sag of 24.5 mm |
| Rear wheels' centres | X -1.2395, Y 0.279, Z ±0.752 | the same, sag 14 mm |
| Tyres, 205/50 R15 all round | radius 0.293, width 0.205 | size: manual; 7.5 x 25.4 + 0.50 x 205 mm |
| Wheels | 7.5 x 15, light alloy | manual |
| Discs | 281 x 26 in front, ventilated, four-piston calipers; 251 x 10 behind, one piston (mm) | manual |
| Driver's eye, on the left | (-0.13, 1.08, -0.32) | the model's |
| Width inside, front / rear seats | 1.335 / 1.340 | manual |

The sag: the kerb weight of 1300 kg (manual) with a 75 kg driver, 880 kg of it on the front wheels (the car's list of masses; the
manual's axle loads of 940 and 810 kg, less four passengers of 75 kg and 75 kg of luggage, give 890), on tyres of 176 kN/m at 2.2 bar
(estimate).

Body: five doors, two box, five seats. Engine ahead of the front axle's line, gearbox beside it on the left; propeller shaft in three
sections under the floor; rear differential on the subframe between the rear struts; tank 57 l (manual). Steering wheel on the left.

## The differentials

### In the car's file

```ron
drive: (
    driven_axle: Front,                    // the gearbox sits at this axle
    drive: (diff: Open, mount: Body([..])),
    transfer: None,
    centre: (                              // optional: full-time drive to the other axle
        drive: (diff: TorqueSensing(bias: 5.0, bias_coast: 5.0), mount: Body([..])),
        driven_share: 0.47,                // of the input torque, to `driven_axle`
        final_drive: 2.263,                // the other axle's: propeller shaft over carrier speed
        input_axis: (-1.0, 0.0, 0.0),      // the propeller shaft
        shaft_inertia: 0.075,              // on the other axle's carrier
        viscous: (torque: 98.0, at_rpm: 100.0, exponent: 0.75, newtonian_rpm: 5.0), // optional
    ),
),
```

`centre` and `transfer` are two answers to one question, so a car has one of them at most. Both axles have the same overall ratio. The
centre differential sits after the gearbox's final drive, so its speeds are the wheels'.

### The laws

| Part | Law |
|---|---|
| Epicyclic centre differential | the gears fix the shares: front s T, rear (1 - s) T. No power is made or lost in it, so its input turns at s w_front + (1 - s) w_rear |
| Viscous coupling, between the two outputs | T(d) = torque x f(d) / f(at_rpm), f(d) = d / (1 + (d / newtonian_rpm)^2)^((1 - exponent) / 2): a straight line at small speed differences, a power law above, from the faster axle to the slower |
| Torque-sensing differential | the worm gears' friction grows with the torque they carry: one wheel can get up to `bias` times the other's torque. The friction torque is at most T_in / 2 x (B - 1) / (B + 1), T_in being what is left of the axle's torque behind the gears' losses, and it acts against the wheels' speed difference; at rest against each other the wheels share as the road asks, within that |

With B = 5 the friction reaches a third of the input torque: 5 parts of 6 to one wheel, 1 to the other. With one wheel in the air there is
no torque to multiply and the other gets none. `bias_coast` is the ratio when the torque is the engine's braking: the gears' thrust then
rests on the other washers.

### In the solver

The clutch's constraint reaches all four wheels, by the shares. The viscous torque is worked out at the start of the evaluation from the
speeds, like the tyres' forces, and never exceeds what would bring the two axles to one speed within `constraint_tau`: stable for any
figures in the file. The torque-sensing friction is a saturated constraint, as the clutch-type differential's, its capacity from its own
axle's input: the gearbox's share and the coupling's torque.

Checks: the shares; the torques reported are those that move the wheels; power in equals power out and the couplings' heat; reactions on the body close; the
older cars' traces unchanged.

### Non-goals

The coupling's heating (its torque falls as the fluid warms, then jumps when it expands against the plates); the inertia of the worm
gears and planets; tooth play.

## Her turbocharger's figures

For the turbocharger's part of the engine, whose format and law are in `2026-12-29-soffione-design.md`. Her own engine, 210 PS:

| Figure | Value | Basis |
|---|---|---|
| Make and kind | one compressor and one radial turbine on a shaft, wastegate worked by a valve on the pressure line | manual |
| `compressor` | inlet 0.0488 m, outlet 0.069 m | homologation form |
| `turbine` | wheel 0.0589 m, throat 7.1e-4 m2 | wheel: form; throat: A/R 0.48 in (one-make site, weak) x 58 mm to the section's middle (estimate) |
| `rotor_inertia` | 7.7e-5 kg m2 | scaled with the fifth power: 6.4e-6 x (69 / 52)^5 + 10.6e-6 x (58.9 / 43)^5 |
| `wastegate.valve` | 0.032 m | estimate |
| `wastegate.boost` | 201,300 Pa up to 3500 rpm, 180,000 at 5750 | largest boost 1 bar over the ambient: manual; its fall towards the highest power: estimate |
| `wastegate.band` | 6000 Pa | as il Soffione's |
| `intake_volume` | 0.010 m3 | estimate: pipes and the cooler across the nose |
| `displacement` | 0.001995 m3 | manual |
| `filling` | 0.92 | 151 kW x 330 g/kWh x 12 parts of air = 0.166 kg/s at 5750 rpm, 180,000 Pa and 333 K (consumption and mixture: estimates) |
| `charge_temp`, `exhaust_temp` | 333 K, 1200 K | estimates |
| `bearing_drag` | 3.0e-6 N m s | as il Soffione's |

Below 3500 rpm `wot` becomes the torque at the full pressure (estimate); the manual's curve, now in the file, is then what the car's test
compares with.

## The physics

`assets/cars/grintosa/car.ron` holds every figure with its basis; `crates/m7-physics/tests/grintosa.rs` works out again those derived from others.
She fits three sizes of tyre and three engines: her own 210 PS, the later version's 215 and the first one's 185.

What she did in her tests (31 December 2026), beside what is published. Each published figure has its kind: a *test* is a magazine's road test, as
a page quotes it; the *claim* is the maker's. The sprints are the driver's all cars share, from idle, whose changes take 0.84 s.

| What | In the simulation | Published |
|---|---|---|
| Weight in front, laden | 930 of 1750 kg | 940 (manual) |
| Top speed | 227 km/h; 230 with the 215 PS, 215 with the 185 | tests 212 and 215, and 208 of the 200 PS version; claim 220 |
| 0-60 mph | 7.1 s; 6.8 to 7.7 with changes of 0.5 to 1.4 s | tests under 6, 6.0, and 6.3 of the 200 PS version |
| 0-100 km/h | 8.2 s; 7.7 with the 215 PS, 8.6 with the 185 | claim 5.7, which a test of 1992 says its car did not match |
| Standing kilometre | 28.2 s | 26.1 of the 200 PS version (a table without a source) |
| Torque at 1500, 2000, 2500 and 3000 rpm, steady running | 146, 280, 291 and 296 Nm | 125, 183, 250 and 285 (manual's curve) |
| Boost, to 90 % of its rise at 3000 rpm | 1.5 s | unproven: no figure found |
| Shortest stop from 100 km/h with no wheel locked | 43.6 m | not found |
| Grip on a 40 m circle | 0.75 g | not found |
| Roll | 5.5 degrees per g | not found |
| Turning circle, over the tyres | 11.7 m | 10.4 (manual; how measured not said) |

Misses: she is slower from rest than every published figure, faster at the top, has her boost earlier in steady running and turns in a wider
circle. No figure was changed for any of this.

**The torque below full boost.** At 2000 rpm the steady boost takes nine seconds to come. With the engine speed rising by 100 and 250 rpm a second she
has 194 and 164 Nm there, on either side of the manual's 183, and 291 and 254 at 2500 rpm for its 250. How the manual's curve was measured is not said.

**The rear valve.** The manual gives its share beyond the cut-in, 0.36, and that it feels the load; the cut-in's pressures were not found. They are worked out as the
other cars': front and rear at the grip together in a stop of 0.85 g. The front wheels lock first on every grip tried, from 0.5 to 1.0 of the tyres'.

**A bend on a closed throttle and on the brake.** At 80 km/h on dry tarmac, the steering held still, she keeps her line at up to 0.7 g with no pedal, with
5 and with 10 % of it.

**Her balance under power.** Full throttle from a steady bend of 17.5 or 40 m, in first to fourth gear (probes run by hand on 31 December 2026).

| Ground | What she does |
|---|---|
| Dry tarmac | she runs wide in every bend tried, also when the boost arrives in the bend; her tail stays in |
| Half the grip, and gravel | she runs wide first; in first and second her tail comes out, past 20 degrees after 1.9 to 4.5 s. In third on the 40 m bend it stays in |

On dry ground the front share decides it: with 0.30 of the torque in front, not the manual's 0.47, her tail comes out in the 17.5 m bend, with 0.10
on the 40 m one too. The weight does not: with half of it behind she runs wide still more. These figures of the drive and the tyres are estimates:

| Figure | Basis | Tried | What it moves |
|---|---|---|---|
| The tyres' reference load, 3000 N | estimate | 4500 N | front and rear slip angles at 0.72 g on dry tarmac 4.7 and 3.0 degrees, not 7.3 and 3.5: she still runs wide |
| The rear differential's bias, 5 | an enthusiasts' site | 2.5, and an open one | dry: nothing to speak of; at half the grip her tail comes out with 2.5 as with 5, and stays in with an open one |
| The viscous coupling's torque | another car's | half to twenty times | dry: nothing to speak of; at half the grip the tail comes out at much the same time |
| The coupling's place, across the centre differential's outputs and turning at the wheels' speed | assumed: the drawing seen does not show it | five times the torque; on the propeller shaft it would have 4.2 times | as the line above |
