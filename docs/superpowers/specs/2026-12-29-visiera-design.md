# La Visiera: a very short wedge coupé with the engine across behind the seats

Design note, 29 December 2026.

La Visiera (trade word: berlinetta) is an original design inspired by the short mid-engined coupés of the 1970s: a steel centre section
with frames at each end, plastic panels, a V6 across the car behind two seats, the gearbox under and behind it, rear drive.

**The name.** The windscreen wraps round the cabin like a helmet's visor. Key `visiera`. Searched on the web on 29 December 2026 as a car,
a maker and a nickname, in Italian and in English: no vehicle of that name found.

**The version.** One throughout: the road car as the base homologation form of October 1974 has her, 190 PS, two valves a cylinder, five
gears, 14 in wheels, the same tyres in front and behind. The air deflector on the roof and the spoiler on the tail came with the cars from
1 November 1974, four-piston brakes and a hand brake on four wheels in a later extension: she has none of them.

## The frame

What the model is built on. Coordinates are the game's: X forward, Y up, Z right, origin on the ground in the middle of the wheelbase.

Kinds: **form** = the homologation form of October 1974 with its extensions, its weights are declared, and lighter than the car as weighed;
**drawing** = a period drawing measured on screen, not kept; **test** = a period magazine's road test, its figures table;
**database** = published specification tables, which name no source; **photo** = measured by proportion on photographs, looked at and
not kept; **derived** = worked out from the figures here; **estimate**.

| Figure | Value | Basis |
|---|---|---|
| Wheelbase | 2180 mm | form |
| Track, front / rear | 1430 / 1460 mm | form; two databases say 1433 / 1457 |
| Length | 3710 mm | form; test 3708 |
| Width | 1760 mm, over the rear arches | form; test and most databases 1750 |
| Height | 1110 mm, unladen | form; databases 1114, test 1115 |
| Overhang, front / rear | 885 / 645 mm | drawing: a four-view of 1973 in a museum's public viewer, measured on screen, good to about 10 mm; together 1530, the length less the wheelbase. The form's small side view gives about 895 / 638, two side photographs 896 / 634 |
| Front wheel's centre | x 1.090, y 0.3070, z 0.715 m | half the wheelbase and track; height derived: the tyre's radius less its sag |
| Rear wheel's centre | x -1.090, y 0.3027, z 0.730 m | the same |
| Foremost point / rearmost point | x 1.975 / -1.735 m | derived from the overhangs |
| Tyres, all four | 205/70 R14: radius 321.3 mm unloaded, section 205 mm, about 164 mm on the ground | test and databases; radius derived, 14 x 25.4 / 2 + 0.70 x 205; tread estimate |
| Wheels, all four | 7.5 x 14 in, light alloy | form; the alloy: test |
| Ground clearance | 130 mm at the lowest point | database; how the car was loaded is not said |
| Sill's lower edge | about 155 mm up | photo, nobody aboard |
| Seats | two, the driver on the left | databases |

She stands level: the body's frame of reference is the car with its driver alone and full tanks.

## The physics

`assets/cars/visiera/car.ron`; every figure has its basis and working beside it there, and `crates/m7-physics/tests/visiera.rs` works
them out again. The layout needs no new code: the crank lies across the car and, through four meshes, turns as the wheels; the front is
a double wishbone whose lower arm is a transverse arm and a forward strut; the rear is a strut whose foot is held by three rods, the two
sides of a reversed wishbone and a radius arm.

| Part | Figure | Basis |
|---|---|---|
| Weight | 1030 kg with full tanks, 1105 with the driver | a period test of 1975 as a database quotes it; 980 kg quoted by the maker, 880 without fuel and tools in the form |
| Engine | 2418 cc, 190 PS at 7000 rpm, 225.6 Nm at 4000 | form; the test of 1976 has the power at 7400 |
| Engine option | the same in rally tune, 240 PS at 7800 rpm, 274.6 Nm at 4500 | databases, which disagree up to 275 PS; the lowest |
| Highest engine speed | 7800 rpm | form |
| Gears | 3.554, 2.459, 1.781, 1.320, 0.986, reverse 3.300, the transfer train of 33/30 in them, final drive 65/17 | form; a database's speeds in the gears count the train twice |
| Differential | plates, 40 % | form; the 40 %: databases |
| Brakes | ventilated discs, 271 mm, pistons of 48 and 38 mm, no servo | form; the test has discs of 251 mm |
| Tyre option | 205/50 R15 in front, 225/50 R15 behind | database: the sizes |
| Spring rates, bars, dampers, joints, alignment, pressures, drag | as in the file | estimates and assumptions |

The battery is in the engine bay, on the left (form); where there, is read by eye off photographs looked at and not kept.

**The yaw inertia** is that of the 35 listed items, the steel frame, the driver and the wheels at their places: the body's 906 kg m2 about
the car's mass centre and the wheels' 282, 1188 in all. Divided by the mass and by the mass centre's distances to the two axles that is
0.95: the ends of so short a car answer almost independently.

| Result (own engine, 205/70s, driver alone) | She does | Published |
|---|---|---|
| Weight on the front wheels, as weighed | 39.0 % | 37 % (test of 1975); 46 % in a forum |
| Top speed | 242 km/h | tests: 237 (1975), 225 (second of 1975: 140 mph); claims: over 230 (form), 232 (maker), 230 (handbook) |
| 0-100 km/h, a driver's changes of 0.84 s | 6.9 s | test of 1975: 6.8 s; claim (maker): 6.8 s; a table without a source: 7 s |
| 0-60 mph | 6.7 s | second test of 1975: 6.8 s; test of 1976: under six |
| 0-160 km/h | 14.8 s; to 100 mph 14.9 | test of 1975: 16.0 s, a miss; second test of 1975, to 100 mph: 17.6 s, a miss; a table without a source: 17.6 s |
| Standing kilometre | 26.4 s | test of 1975: 26.7 s; claim (maker): 26.4 s; a table without a source: 28.6 s |
| Stop from 100 km/h | 42.8 m | not found |
| Limit on a radius of 40 m | 0.83 g | not found |
| Understeer from 0.1 to 0.4 g | -0.20 deg/g: slight oversteer | in words: no understeer |
| Roll | 3.9 deg/g | not found |
| Turning circle | 10.6 m | not found |

The two tests of 1975 are two magazines' and were read as web pages quote them, the test of 1976 on its magazine's own page; none says who
was aboard. The 6.8 s stand for 100 km/h in one test and for 60 mph in the other. The quoted line of the first also has 180 km/h in 18.4 s,
2.4 s after 160, which takes more power than she has: at least one of its figures is wrong.

**When her tail goes** (31 December 2026; two slides of a drive on the lot, run again from their recorded state with the same pedals and a
scripted driver at the wheel, 1080 degrees from lock to lock turned at up to 700 degrees a second): after lifting off at 85 km/h she takes
1.2 to 1.3 s from 5 to 15 degrees of slip. Opposite lock 0.2 s after the 5 degrees catches her, at 0.4 to 0.6 s it depends on the
driver's reaction (0.10 or 0.15 s), at 1.1 s it is too late, and a late catch often ends in a spin the other way. With one figure changed at a
time, the balance of grip front to rear decides most: 5 % more or less at the rear tyres moves the last moment by 0.1 to 0.3 s. Then
comes the yaw inertia. The tyres' forces, the bars and the differential's ramps are estimates or assumed, so how much time a driver has is
not proven. The wheelbase was not varied by itself.

**Weak points**, in the order in which a better source would help: the springs, bars, dampers and alignment, which set the balance; the
suspension's joints; the parts' weights and places, which set the split; the drag; the frame's
torsional stiffness, 24000 Nm/deg here and probably too high.
