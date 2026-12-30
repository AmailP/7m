# Il Soffione: a turbocharged 2+2 coupé of the later 1980s

Design note, 29 and 30 December 2026. Key `soffione`, il Soffione.

## The version

Model year 1986, the first year: four cylinders in line, 2479 cc, one turbocharger with charge air cooling, 220 PS, without catalyst;
gearbox and final drive in one case at the rear axle; struts in front, semi-trailing arms and torsion bars behind. It is the version
with the best data: its homologation form (valid from 1 June 1986) gives sizes, gears, brakes and the turbocharger's wheels.

Everything is of this version: engine, frame, suspension, gearbox, brakes, tyres and weight.

## The car's frame

Metres, chassis axes: X forward, Y up, Z right; origin on the ground, halfway between the axles, on the centreline.
"Form" is the homologation form (sizes to 1 %), "database" two enthusiasts' data sheets that agree.

| What | Value | Basis |
|---|---|---|
| Wheelbase | 2.400 | form |
| Track, front / rear | 1.477 / 1.451 | database |
| Overhang, front / rear | 0.860 / 0.970 | form |
| Length | 4.230 | form; nose at X +2.060, tail at -2.170 |
| Width | 1.735 | database; the form has 1.745 over all and 1.735 for the body at the rear axle |
| Height | 1.275 | database, unladen |
| Ground clearance | 0.125 | database, unladen |
| Front wheels' centres | X +1.200, Y 0.300, Z ±0.7385 | wheelbase, track; height: the radius less the tyre's sag under the driver and a full tank |
| Rear wheels' centres | X -1.200, Y 0.300, Z ±0.7255 | the same |
| Front tyre, 205/55 R16 | radius 0.316, width 0.205 | size: period road test, database; 8 x 25.4 + 0.55 x 205 mm |
| Rear tyre, 225/50 R16 | radius 0.316, width 0.225 | the same; 8 x 25.4 + 0.50 x 225 mm |
| Wheels | 7 x 16 in front, 8 x 16 behind | diameter: form; widths: period road test |
| Discs | 298 x 28 in front, 299 x 24 behind (mm), four-piston calipers | form |
| Driver's eye, on the left | (-0.25, 1.03, -0.36) | estimate, below |
| Steering wheel to brake pedal | 0.585 | form |
| Steering wheel to the rear seat's back | 1.310 | form |
| Seat to roof lining, front / rear | 0.950 / 0.850, along the seat's back | form |
| Width inside, front / rear seats | 1.300 / 1.120 | form |

The eye: the lining is taken 40 mm under the roof's outside, at 1.235; 0.950 along a back leaning 15 degrees puts the pressed seat at
0.317; the hip 0.09 above it and the eye 0.62 above the hip give 1.03. Its place along the car is about 0.5 behind the steering wheel.

Seats: 2+2. The engine leans 30 degrees (form). Fuel: 80 l in a plastic tank under the boot (form).

The name: searched on 29 December 2026 in Italian and English as a car, a maker and a nickname; nothing found.

## What he does

From `crates/m7-physics/tests/soffione.rs`, with the driver, a full tank and the first engine and tyres unless said.

| What | He | Published |
|---|---|---|
| Torque at 3500 rpm, power at 5800 | 329 Nm, 163 kW | 330 Nm, 162 kW (database); the points of his table |
| Pressure at full load, 3000 / 5800 rpm | 1.74 / 1.52 bar | 1.75 / 1.52 (database, quoting the workshop manual); held by the wastegate as his table says |
| Torque in steady running at 1000 / 1500 / 2000 / 2500 / 3000 rpm | 166 / 231 / 306 / 317 / 324 Nm | 156 or 167 / 192 or 232 / 271 or 272 / 300 or 307 / 311 or 330 (the maker's brochure prints the curve twice, as torque and as power, and the two differ): too strong by 12 % at 2000 and 3 % at 2500, a miss |
| The pressure held, reached in steady running from | 1580 rpm, 1770 with the published figures at their late ends | about 3000, or 2200 (two sources; neither says whether in steady running or in a pull): too early, a miss |
| Time to 90 % of the boost's rise at 2000 / 3000 / 4000 rpm held, after ten seconds at a tenth of the throttle | 2.3 / 0.9 / 0.6 s | unproven: no published time found |
| The same, later engine | 4.1 / 1.2 / 0.7 s | unproven |
| Fourth gear, full boost, three seconds off the throttle to 2500 / 3500 rpm, then to 1.5 bar | 0.74 / 0.48 s | unproven |
| Flat out in fourth, 40 to 100 km/h | 10.2 s | 11.9, a named magazine's test, July 1985 (a lap-times site's figure, seen in a search's extract): too quick, a miss |
| Flat out in fifth, 60 to 120 km/h | 12.5 s | 15.1, the same test: a miss |
| Later engine: fourth, 60 to 100; fifth, 80 to 120 km/h | 6.3; 8.0 s | 8.5; 10.3, a named magazine's comparison of 1988 (as an owners' forum copies it): a miss |
| Top speed | 255 km/h | 244.4, a named magazine's test of November 1986 (as a club's page copies it); 245, the maker's claim; 252, a named magazine's test; 255, a named magazine's test of a car whose engine is not said |
| 0-60 mph | 6.6 s | 6.30, a named television test; 5.9, a named magazine's test: a miss |
| Quarter mile | 15.3 s at 96.7 mph | 14.60 s at 95.0 mph, the same television test: a miss |
| 0-100 km/h | 6.9 s | 6.3, a named magazine's test of a car of 1470 kg, and the maker's claim; 5.9, another's test; 6.1, a named weekly's comparison that does not say whether it measured: a miss |
| On a circle of 40 m | 0.84 g | 0.88 to 0.91 (forum): a miss |
| 100-0 km/h, any pedal | 41.9 m, the front wheels locked | 40.2 (forum, 37.5 from 60 mph, by the square of the speed) |
| 100-0 km/h, no wheel locked | 43.4 m | |
| First wheel to lock | a front one, at 0.95 g; in front on every grip from 0.5 to 1.0 | |
| Turning circle | 10.3 m | 10.3 (two databases), which his rack's travel is set by |
| Step of the physics | 61 us, la Scheggia 45 in the same run | |

### Why he misses

Found by changing one thing at a time; his file keeps its figures.

**The sprint.** The published times, each with its kind; one comes with the weight as tested, none with the start:

| Published | Time | Kind |
|---|---|---|
| 0-60 mph | 6.30 s | named television test, 1986 car, 3020 lb listed (as a database quotes it); taken as the American version |
| Quarter mile | 14.60 s at 95.0 mph | the same test |
| 0-60 mph | 5.9 s | named magazine's test, 1987 (as an encyclopedia quotes it; it gives no reference for it) |
| 0-60 mph | 5.9 s | table without a source |
| 0-60 mph, quarter mile | 6.0 s, 14.6 s at 97.5 mph | a named magazine's test of the 1986 car, as an owners' forum quotes it (seen in a search's extract only) |
| 0-100 km/h, 0-140 km/h | 6.3 s, 11.5 s, and 244.4 km/h; 1470 kg as tested | a named magazine's test, November 1986, as a club's page copies it with the weather and the weight |
| 400 m | 14.5 s at 157.0 km/h | the same test |
| 0-100 km/h | 5.9 s, and 252 km/h | a named magazine's test, as a collectors' page quotes it, without the issue |
| 0-100 km/h | 6.1 s, and 253 km/h | a named weekly's comparison, 1986; whether it measured them is not said |
| 0-100 km/h | 6.3 s | the maker's claim; the period magazine that quotes it could not test it and thought it cautious |
| 0-100 km/h, later engine | 5.9 s | table without a source |

He is held against the named tests, to 60 mph; a claim stands beside him as a claim. The driver is the one all cars share
(`tests/sprint/mod.rs`), whose changes of gear take 0.84 s. He is 0.3 s behind the first test to 60 mph and 0.7 over the quarter mile,
which he ends at about the tested cars' speed (96.7 mph beside 95.0 and 97.5). That speaks for time lost early, at the start and in
the changes, more than for missing power; the tested cars' weight on the day is not known.

The largest part is the time without drive in the one change of gear on the way, an assumed figure for a driver with a clutch pedal; no
test says how it changed. Next comes an overboost he does not have: a period road test says that under full acceleration the torque rises
by a tenth for a short time. How long the boost takes to build is unproven.

| Changed alone | 0-60 mph | 0-100 km/h |
|---|---|---|
| nothing | 6.62 s | 6.91 s |
| changes of 0.4 s for 0.84 | 6.15 | 6.44 |
| a tenth more torque at every moment, the most an overboost could do | 6.25 | 7.27, with a second change of gear on the way |
| no loss in gearbox and final drive | 6.34 | 6.60 |
| half the engine's inertia | 6.39 | 6.67 |
| half the rotor's inertia | 6.52 | 6.81 |
| grip along the road 1.1 / 1.2 / 1.4 times | 6.53 / 6.51 / 6.49 | 6.82 / 6.79 / 6.78 |
| changes of 0.4 s and grip 1.2 times | 6.04 | 6.33 |

**Grip on a circle, 0.84 g against 0.88 to 0.91** (an owners' forum; the way it was measured is not said). The front tyres give up first.
Their grip, 1.05 at 3481 N, is assumed; the loaded outer tyre has less of it, by an assumed law.

| Changed alone | Limit |
|---|---|
| nothing | 0.839 g |
| grip across 1.1 times, all / front / rear | 0.895 / 0.896 / 0.838 |
| no loss of grip with load | 0.880 |
| no loss of grip with camber | 0.842 |

**The pressure in steady running from 1580 rpm, against 2200 or 3000.** The turbine's share of its best efficiency on an engine, the
exhaust's temperature at low speed and the nozzle's flow are published ones, all three of the same nine set-ups of a two-litre four with
smaller turbines (a university thesis); that they hold for this larger wheel is assumed. The published spread moves the start by some 50
rpm each way:

| Changed alone | 95 % of the pressure from | bar at 1500 rpm |
|---|---|---|
| nothing | 1580 rpm | 1.39 |
| nozzle's flow at the ends of its range, 0.60 / 0.73 of the throat | 1530 / 1640 | 1.54 / 1.29 |
| exhaust at the hot / cold end of its range | 1530 / 1640 | 1.54 / 1.29 |
| the turbine's share at the high / low end of its range | 1550 / 1620 | 1.48 / 1.31 |
| nozzle, exhaust and the turbine's share all at their late ends | 1740 | 1.19 |
| filling 0.75 / 0.65 for 0.84 | 1660 / 1760 | 1.27 / 1.18 |
| nozzle and exhaust at their late ends and filling 0.75 | 1770 | 1.17 |
| the turbine's share of another turbocharger in the same thesis: 0.74 at 1600 rpm, 0.79 at 1800, 0.83 from 1950 | 1680 | 1.33 |
| wastegate's band 28 kPa for 6 | 2190 | 1.39 |
| turbine at its best efficiency at every speed | 1470 | 1.72 |

The likely reason is the wastegate. A workshop page has its spring begin to open at 0.2 bar over the ambient and fully open at about 0.48,
so a bare spring would have a band of some 28 kPa; but in this car a control unit moves the valve, and for what it does below 3000 rpm no
source was found. The brochure's torque at 2000 rpm, about 1.54 bar by this engine's figures, would fit a valve that opens earlier or a
lower pressure asked for there. The band stays at 6 kPa, inside the +- 0.03 bar the manual gives, and the difference stays a miss.

**The pulls from low revs, 1.7 s too quick in fourth and 2.6 in fifth.** This is the size of the early boost in seconds. The tests' load is
not known, and the lag in them cannot be told from the torque: the first weighed the car at 1326 kg, he is 1280 without his driver.

| | 40 to 100 in 4th | 60 to 120 in 5th | later engine, 60 to 100 in 4th | 80 to 120 in 5th |
|---|---|---|---|---|
| published | 11.9 s | 15.1 s | 8.5 s | 10.3 s |
| he, the driver alone | 10.2 | 12.5 | 6.3 | 8.0 |
| with a passenger | 10.7 | 13.1 | 6.6 | 8.3 |
| nozzle, exhaust and the turbine's share at their late ends | 10.8 | 13.3 | 6.8 | 8.6 |
| the same with a passenger | 11.4 | 13.9 | 7.1 | 9.0 |

At 1470 kg, the weight of the test of November 1986, he takes 11.0 and 13.4 s for the first two. From rest at that weight, beside that test: 0
to 100 km/h in 7.2 s (6.3), 0 to 140 in 12.7 (11.5), 400 m in 15.5 at 152 km/h (14.5 at 157). So he is too slow from rest and too quick from low
revs. Two more of its figures are not used: a kilometre in fifth from 30 km/h in 38.1 s, because the game's own clutch slips there
where the tester's was closed, and a standing kilometre in 28.3 s, which cannot follow 400 m in 14.5 s at 157 km/h and must be a slip in the copy.

The 0.9 s to 100 km/h at that weight are the launch and the changes of gear. He takes 2.0 s to 30 km/h: the shared driver lets the clutch in from
idle, and the engine stays at 2100 to 2300 rpm for 1.5 s, before the boost. One change falls before 100, 0.84 s without drive; a change of
0.3 s, a guess at a tester's quickest, takes 0.57 s off (6.6 s) and leaves 0.3 s to a launch from higher revs. From 100 to 140 he takes 5.5 s,
one change with it, beside the test's 5.2. His top speed at 1470 kg is 254.7 km/h, beside its 244.4.

**In a pull the boost comes later than in steady running.** Flat out from a steady speed, to 90 % of the boost the wastegate holds there:

| From | Third gear | Fourth gear |
|---|---|---|
| 1500 rpm | 2.9 s, at 2350 rpm | 3.7 s, at 2070 rpm |
| 2000 rpm | 1.8 s, at 2570 rpm | 1.9 s, at 2330 rpm |
| 2500 rpm | 1.2 s, at 2920 rpm | 1.1 s, at 2720 rpm |
| lifted at 3500 rpm for one second, then flat out | 0.34 s | 0.35 s |

So the two sources' 2200 and 3000 rpm can both be met in a pull. The steady torque at 2000 rpm stays 12 % too strong and the pulls in one
gear stay too quick: the miss stands.

## The turbocharger

A part of an engine in `car.ron`, for any car: an engine with `turbo:` is turbocharged, one without it is as it was, to the bit.
SI units; pressures are absolute, in Pa.

```ron
(
    id: "2.5",
    wot: [...],            // full-load torque AT the pressure of wastegate.boost at each speed
    ...
    turbo: (
        rotor_inertia: 1.05e-4,          // kg m2: both wheels and the shaft
        compressor: (inlet: 0.0443, outlet: 0.066),   // m: the wheel's diameters where the air enters and leaves
        turbine: (wheel: 0.065, throat: 6.0e-4),      // m, m2: the wheel's outer diameter; the housing's narrowest section
        wastegate: (
            valve: 0.038,                             // m: the valve's diameter
            boost: [(3000.0, 175000.0), (5800.0, 152000.0)],  // rpm, Pa: the pressure held, straight between, flat outside
            band: 6000.0,                             // Pa: from shut to fully open, half below and half above that pressure
        ),
        intake_volume: 0.009,            // m3: compressor to throttle, with the cooler
        displacement: 0.002479,          // m3
        filling: 0.84,                   // share of the displacement filled at the manifold's pressure and temperature
        charge_temp: 316.0,              // K: after the cooler, or after the compressor without one
        exhaust_temp: 1200.0,            // K: before the turbine at full load, from 3000 rpm on
        bearing_drag: 3.0e-6,            // N m s: torque of the bearings' oil per rad/s
    ),
)
```

### Where the figures come from

| Figure | Source, best first |
|---|---|
| Wheel diameters | homologation form, turbocharger maker's data |
| `throat` | the housing's number where it is a section in cm2; from an A/R: A/R times the radius at the section's middle |
| `rotor_inertia` | measured; else scaled from a measured rotor with the fifth power of each wheel's diameter: compressor 6.4e-6 kg m2 at 52 mm, turbine with shaft 10.6e-6 at 43 mm (published, pendulum) |
| `boost` | workshop manual, period road test's gauge |
| `wot` below the speed of full boost | the torque the engine would give at that pressure. The published curve is lower there because the pressure is: that comes out of the law, and the car's test compares it |
| `filling` | published power: air = fuel consumption at full load x mixture; divided by displacement, speed and density |
| `intake_volume` | pipes from their diameter and length, cooler from its size |
| `bearing_drag` | oil shear in two floating bushes and the thrust bearing |

### The law

Two states: the rotor's speed w and the pressure p2 between compressor and throttle, kept as its difference from the ambient p0
(101,325 Pa, 293 K). The throttle's state m (0 to 1) is the ratio of the manifold's pressure to p2, as before.

| Quantity | Law |
|---|---|
| Engine torque | (wot + friction) x m x p2 / boost(rpm) - friction |
| Air into the engine | filling x m p2 / (R charge_temp) x displacement x speed / 4 pi |
| Compressor's head | ideal head for p2 = 0.60 U^2 - 2.5 v^2; U the wheel's tip speed, v the air's speed at its inlet, at the ambient density. It gives the flow, forward or back |
| Compressor's torque | flow x work / w, work = (0.835 - 0.78 v / U) U^2: slip of twelve blades, swept back. The flow counts for at least v = 0.08 U, the surge line: what the engine does not take of it flows back, through a recirculation valve or in surge |
| Exhaust | the engine's air and its fuel, 1 to 13 |
| Pressure before the turbine | p3 from the cone law, flow x sqrt(R T3) = 0.673 x area x sqrt(p3^2 - p0^2), the area being the turbine's 0.665 x throat and the open valve's 0.7 x its own. Behind the turbine: the ambient |
| Exhaust temperature | 750 K with the throttle shut, at full throttle 820 K at 1000 rpm, 998 at 1500, 1098 at 1800 and `exhaust_temp` from 3000 on, straight between; between the two by the throttle's state m; 500 K with the fuel cut |
| Turbine's torque | power / w; power = its share of the flow x c^2 / 2 x 0.65 x e x (1 - (U / c / 0.68 - 1)^2), c the jet's speed, c^2 / 2 = cp T3 (1 - (p0 / p3)^0.25), cp 1148 J/kg K; e the share left on an engine: 0.90 at 1000 rpm, 0.75 at 1300 and 1400, 0.79 at 1500, 0.87 at 1600, 0.92 at 1700, 0.98 from 1800 on, straight between |
| Rotor | rotor_inertia x dw/dt = turbine - compressor - bearing_drag x w |
| Pressure | dp2/dt = R charge_temp / intake_volume x (compressor's flow - engine's flow) |

The compressor's work is never below 0.3 U^2, its flow turns smoothly below 15 m/s, and p2 is never below 0.1 p0.

All these figures are the same for every car and stand in `m7-physics`'s `turbo.rs`. Published, for nine set-ups of one two-litre four,
three turbines on three manifolds (a university thesis): e, their mean, which there is the factor that brings a simulation with the
cylinders' pulses to the measured speed of the rotor; the exhaust's temperatures (the middle of 740 to 900, 910 to 1085 and 1030 to 1165
K, read off a figure); the nozzle's 0.665 (the middle of 0.60 to 0.73, worked out from the three turbines' flow). That e holds in this mean
over the cycle, and above 1800 rpm, and the way to `exhaust_temp` are assumed. Worked out: 0.835 and 0.673. The others, 0.60, 2.5, 0.78, 0.3, 0.08,
15 m/s, 0.7, 0.65, 0.68, 750 K, 500 K, 3000 rpm and 1 to 13, are estimates typical of small radial machines and petrol engines; published maps of
truck turbines have 0.67 to 0.70 at 0.65 to 0.7. The lag, the speed at which the boost comes and the pressure over the held one after a sudden opening
come out of the law; none is a figure of the file.

The reader refuses a turbocharger that does not settle within 5 % of `boost` at the speed of the engine's most power, throttle open, and a
`rotor_inertia` more than four times off what the wheels' diameters give. Many a slipped unit shows there; one in `exhaust_temp`, `band`,
`intake_volume` or `bearing_drag` may not.

With the figures above, throttle opened from a fifth at constant speed, the time to 90 % of the rise: 2.3 s at 2000 rpm, 1.3 s at 2500,
0.86 s at 3000, 0.49 s at 4000, 0.24 s at 5800 (`turbo.rs`'s test prints them). It grows in proportion to the rotor's inertia.

### What is heard

Whistle, rush of air, wastegate and a smoothed exhaust, driven by the rotor's speed and the pressure of the law above
([the design notes](../../design.md), "The turbocharger's sound"). Lifting off is quiet: owners write that the factory's car returns the air to the intake through a valve
(extracts of forum posts). When that valve opens is not modelled; the air goes back as the compressor's law has it.

### Non-goals

The pulses of single cylinders in the exhaust one by one, surge as an oscillation, the change of `wot` with ignition and mixture as the
boost builds, heat stored in the cooler, thinner air at height, a short overboost, the
exhaust's pressure behind the turbine, what its pressure before the turbine takes from the engine while the boost builds (in steady running it
is in `wot`), and the little air a shut throttle lets by, so that the rotor slows more than a real one when the throttle shuts.
