# Four more cars: la Lepre, la Scatoletta, la Zeppa and la Codamozza

Design note, 29 December 2026.

La Lepre and la Codamozza stood parked at the roadside; la Scatoletta and la Zeppa were models outside the game. All four can
now be driven. They are folders of data on the physics the game has: struts, a rigid axle on leaves, double wishbones with a
De Dion axle, a twist beam. Each file holds its figures with their basis; this note has what they add up to and what is weak.

## What they are

| | la Lepre | la Scatoletta | la Zeppa | la Codamozza |
|---|---|---|---|---|
| Kind | small boxy two-door sports saloon | plain box-shaped three-door hatchback | wedge-shaped four-door sports saloon | small three-door hatchback, cut-off tail |
| Model year | 1972 | 1980 to 1982 | 1987-88 | 1989 to 1992 |
| Engine | 1290 cc, 67 PS, across the front | 903 cc, 45 PS, across the front | 2959 cc V6, 188 PS, along the front | 1108 cc, 56 PS, across the front |
| Gears, drive | 4, front | 4, front | 5 at the rear axle, rear, limited slip | 5, front |
| Front | struts, bar | struts | wishbones, torsion bars, bar | struts, bar |
| Rear | struts, one leaf across | rigid axle, two leaves | De Dion, coils, bar | rigid tube on trailing arms, coils |
| Tyres | 145 R13 | 135 R13 | 195/60 R14 | 135 R13 |
| Mass with driver and fuel | 858 kg | 741 kg | 1277 kg | 870 kg |
| On the front wheels | 57.8 % | 61.5 % | 53.3 % | 57.8 % |

**One consistent version each.** Body, weight, suspension, gearbox and first engine are of one model year's car. The other engines are
those of a sister version (la Lepre's `1.3s` is the sister coupé's, a swap, and says so); they keep the car's own gearbox and masses.
The second tyre is a wider one of the same time.

**Sources.** La Lepre, la Scatoletta and la Zeppa rest on the homologation form of such a car, read from a scan: dimensions, weight,
gear ratios, engine, brakes, wheels; la Scatoletta's final drive, torque and width on the maker's brochure of July 1980. No form was found for la Codamozza: her published figures are from enthusiast databases, which
name no source. Spring rates, dampers, alignment, mass by axle and the tyres' forces were not published for any of them: they are
estimates from geometry or taken from a sister car here, each flagged in the file.

**Names.** La Lepre, la Scatoletta and la Codamozza were searched on 19 December 2026 (the car names' note). "La Zeppa" was searched on
29 December 2026, in Italian as a car's nickname and in English as a car, a model and a maker: no car, model, maker or nickname of that name
was found.

**Colours.** Each car brings the paints of her years (`own_colours`), under plain names of ours. The shades are estimates by eye.

## What the code learned

- `own_colours`: a car's file may name its own paints, which take the palette's place for its option, flag and parked self.
- `bar_nodes` on `DeDion`: the two pairs of chassis nodes that take an anti-roll bar's reaction. A bar that nothing takes is a fault.
- `rear_valve`: the valve in the rear brake line, a cut-in and a share of the rise beyond it. All four have one.
- A car newly built is given up to 3 s more to come to a stand, where the settling before left it moving (`CarInfo::stood_after`).

## What comes out

Regression bands hold these; none is tuned to the figure beside it. Some estimates were chosen for an ordinary result, and say so in the
files: the front coils of la Lepre and la Codamozza (ride frequency), la Lepre's leaf and la Codamozza's rear coils (how far they sink under
load), la Scatoletta's leaf (its stress), and the rear brakes (both axles near their limit at 0.85 g). A scripted driver changes gear, in
0.84 s (an estimate, `tests/sprint/mod.rs`); with changes of 0.5 to 1.4 s a sprint is 0.4 s to 0.9 s quicker and 0.6 s to 1.3 s slower.

| | Found | Published |
|---|---|---|
| la Lepre: top speed | 157.8 km/h | 150 |
| 0-100 km/h, kilometre | 13.6 s, 35.3 s | 11.6 and 13.8 s, 34.2 and 36.2 s |
| la Scatoletta: top speed | 140.8 km/h | 140, 138 to 140 |
| 0-100 km/h | 18.3 s | 17.3 to 19.1; 19.1 for her own years |
| la Zeppa: top speed | 236.3 km/h | 215.3 tested, 220 to 222 claimed |
| 0-100 km/h | 7.7 s | 8.2 tested, 7.3 to 7.5 claimed |
| la Codamozza: top speed | 165.1 km/h | 155 to 156 |
| 0-100 km/h | 14.9 s | 15.2 |

**Misses.** Three are too fast at the top: by 5 % (la Lepre), 6 to 7 (la Codamozza), 6 to 10 (la Zeppa); la Scatoletta is within 1 % of
the brochure's figure, on a part of the torque curve that is an estimate, and 0.8 s quicker to 100 than the time given for her own years. She
is about 14 kg lighter than the brochure's 680 kg, her masses being worked up from the form's 640. The drag
areas are estimates; the tyres' rolling drag does not grow with speed here, and a real radial's does. The smaller engines run on
the car's own gearing and weight, so their published figures are of other versions: la Lepre 1.1 does 148 km/h (140), la Scatoletta 0.85
130 km/h (125) and 22.8 s (23.2 to 24.2), la Codamozza 1.0 154 km/h (142 to 145) and 17.6 s (16). La Zeppa is about 48 kg lighter than her published
kerb weight, 1250 kg: her masses are worked up from the form's. Nothing was moved to hide a miss.

| | la Lepre | la Scatoletta | la Zeppa | la Codamozza |
|---|---|---|---|---|
| Limit on a 40 m circle | 0.81 g | 0.80 g | 0.89 g | 0.76 g |
| Understeer | 1.0 deg/g | 1.0 deg/g | 0.9 deg/g | 1.4 deg/g |
| Roll | 5.2 deg/g | 7.4 deg/g | 4.8 deg/g | 6.4 deg/g |
| Stop from 100 km/h | 44.2 m | 45.3 m | 44.3 m | 44.5 m |
| First to lock on dry tarmac, the steering wheel straight | rear, 0.96 g | rear, 0.81 g | front, 0.97 g | rear, 0.89 g |
| Turning circle (the rack's travel is set from the published one) | 10.3 m (10.3, the ordinary saloon's) | 9.3 m (9.2, 1 % wide) | 10.9 m (10.9) | 9.6 m (9.3 to 10) |
| Body slip on lifting off at 0.5 g | 2.1 deg | 2.3 deg | 2.3 deg | 2.2 deg |

No measured handling was found to compare these with, but the turning circles.

## Weak points

- **La Codamozza's** physics rests on databases alone (her model's outline on a dimension sheet). Her five gear ratios are published for a sister version with a catalyst and are assumed to be hers.
- **The rear brakes' valve** has the law of the part, and no figures of the part were found: how much it lets on and where it cuts in are
  assumed (see the files). Whether la Codamozza has one is not known. With her heading held, la Scatoletta's rear wheel locks first on
  dry tarmac, the front ones on 0.9 of the grip and less; on the other three the front ones do throughout. With the steering wheel
  left straight, the driver on the left turns the car a little and the right rear wheel, unloaded, comes first on dry tarmac in all but la Zeppa.
- **What the valve gives and costs** hangs on that assumption. The shortest stops from 100 km/h with no wheel locked, beside those with one fixed split
  set by the same assumption (`stops_with_no_wheel_locked` in each car's test):

  | | la Lepre | la Scatoletta | la Zeppa | la Codamozza |
  |---|---|---|---|---|
  | Heading held, valve and split | 42.2 m, 43.8 m | 46.3 m, 46.3 m | 44.0 m, 43.5 m | 43.9 m, 43.6 m |
  | Steering wheel still, valve and split | 50.5 m, 49.6 m | 64.2 m, 62.8 m | 44.1 m, 43.7 m | 52.2 m, 50.9 m |

  With the heading held the valve gains on la Lepre alone, 1.6 m; la Scatoletta is even, la Zeppa and la Codamozza need 0.5 and 0.3 m more.
  With the wheel still all four need 0.4 to 1.4 m more. The car then turns a little, and the right rear wheel, away from the driver, locks from about half the pedal in all but la
  Zeppa. The real valves' figures would settle it.
- **Springs and dampers** are estimates in all four, but for la Zeppa's two rates (an owners' forum); la Scatoletta's front
  coil is il Camoscio's.
- **The transverse leaf** of la Lepre is carried by the rear struts as two rates; the friction between leaves and the arc of its ends are left out.
- **The rear brakes** of la Zeppa stand on the final drive; here they are reacted on the axle.
- **The voices** are weights set by hand after other cars here. Nobody has compared them with a recording.
- **La Zeppa's front apron**, 19 cm up at the end of a long nose, brushes the ground once on a careful lap of the Scrub Loop (2.0 kN,
  0.45 s). Its height is read by proportion off the form's photograph.
- **Astride a windrow** la Zeppa and la Codamozza stay beached, as la Paciosa and la Peperina do.
- **A fall of 10 m on her side** at 50 km/h throws la Zeppa's front wheel past what the linkage has a pose for: the physics stops and R
  puts her back, as may happen to other cars after so hard a hit.
