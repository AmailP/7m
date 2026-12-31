# La Briciola: the frame and the physics

Design note, 29 December 2026.

La Briciola ("the crumb"; trade word: utilitaria sport) is the smallest car of the game: a square two-door saloon three metres long, with its four-cylinder engine
across the front, the gearbox under it in the same oil, the wheels at the corners, and rubber cones for springs.

## The version

Model year 1964, spring and summer: the 1275 cc engine with two carburettors, discs in front, rubber cones. Body, weight, engine, gearbox,
brakes, tyres and suspension are all of that one car. Its rubber springs are the best documented part: for four aboard with luggage, the load on
each wheel and the rate under it are published, and so are the loads at full bump and with the wheel hanging.

## The frame

Metres, car at rest with the driver. The physics and the model are both built on these.

| | | Basis |
|---|---|---|
| Wheelbase | 2.036 | databases; homologation form 2.035 |
| Track, front / rear | 1.207 / 1.176 | form; on the 3.5 inch rims |
| Track on the 4.5 inch rims | 1.242 / 1.203 | form, within 11 and 5 mm |
| Length | 3.054 | databases (120.25 in); form 3.055 |
| Width | 1.410 | form |
| Height | 1.346 | database (53 in); form 1.350, empty |
| Overhang, front / rear | 0.493 / 0.525 | measured on a four-view drawing, within 1 cm; the sum is the published length's |
| Ground clearance | 0.155 | form: 0.162 empty; the driver sinks her front about 9 mm; rounded |
| Wheel centres, front | x 1.018, y 0.228, z 0.6035 | half the wheelbase, half the track, the tyre under the driver's car |
| Wheel centres, rear | x -1.018, y 0.233, z 0.588 | the same |
| Wheels | 10 x 3.5 in, pressed steel, 3.52 kg | form |
| Tyres | 145 R10: radius 0.246 free, width 0.145 | tyre makers' lists: 485 to 492 mm across, 145 to 147 wide |
| Second tyre | 165/70 R10: radius 0.246, width 0.165 | tyre sellers' lists: 485 to 495 mm across |

Origin on the ground, midway between the axles, on the centreline: X forward, Y up, Z right. The driver sits on the left. The engine
and gearbox stand across the car over the front wheels' line, the radiator at the engine's left end, the fuel tank (25 l) on the left in the
boot, the battery under the boot's floor.

## The physics

Every figure stands in `assets/cars/briciola/car.ron` with its basis beside it. The homologation form of this version gives the weight,
tracks, gears, brakes, wheels, engine sizes and the weights of flywheel, crankshaft and rods. The cones' loads and rates come from
suppliers' historical notes. The cones needed new code: a spring whose rate grows with its load, a wishbone's spring on the upper
arm, and a damper by itself (`docs/design.md`, "Suspension").

What comes out (run on 30 December 2026), with the driver alone and a full tank, on the 145s (`crates/m7-physics/tests/briciola.rs`):

| | La Briciola | Published |
|---|---|---|
| Top speed, 1275 | 164 km/h | 156: road test, its magazine not named. A miss, 5 % too fast. Maker's claims: 154, 157 and 159 |
| 0-60 mph, 1275, a driver's changes of 0.84 s | 10.5 s | 11.2: road test, a weekly's of 1964, quoted. A miss, 0.7 s too quick. 10.5 and 12.9: tables without a source; 9.7: worked out by a database |
| Standing quarter of a mile, 1275 | 18.1 s | 18.3: a table without a source; 17.3: worked out by a database |
| Top speed, 1071 | 162 km/h | 149: road tests, the mean of seven magazines'. A miss, 9 % too fast. Claims: 140 and 145 |
| Top speed, 970 | 155 km/h | no road test found. Maker's claims: 153 and 155; 148: worked out by a database; 145: a table without a source |
| 0-60 mph, 1071 | 11.9 s; to 100 km/h 12.6 | 13.1 to 100 km/h: road tests, the mean of six. A miss, 0.5 s too quick; 13.5: a table without a source |
| 0-60 mph, 970 | 13.0 s; to 100 km/h 13.8 | no road test found. Claim: about 12 to 100 km/h; 13.0: a table without a source, which has her quicker than the 1071 |
| Turning circle, to the outer tyre's outside | 9.46 m | about 9.45: form, and the rack's travel is set from it; 9.63: owners' page |
| Front cone at full bump and on the rebound stop, at the wheel | 989 and 244 lb | 1050 and 240: supplier |
| Rear cone, the same | 706 and 106 lb | 670 and 100 |
| Ride frequency, front and rear | 1.57 and 1.66 Hz | 1.57 and 1.64: worked out from the cones' published rates and loads |
| Stop from 100 km/h | 43.1 m with a front wheel locked; none locked, 44.4 m with her heading held by the steering and 53.7 with the wheel still | none found |
| Most lateral acceleration on 40 m; understeer; roll | 0.74 g; 1.3 and 9.4 degrees per g | none found |

None of the road tests was read itself: the 1275's stand as a history of these cars quotes them, the 1071's as a database's means.

The roll is 8.3 degrees per g by the usual hand sum. A fuller static sum by a second reader, with the arms' real movement and the
cones, gives 9.95: as she leans the outer cone, stiffening, gives less
travel than the inner one, softening, takes back, and she rises a little. The run lies between.

Weakest figures, in the order they matter: the tyres' grip and stiffness (a 13 inch tyre's, scaled), the drag area, the dampers, the rear
brake's pressure valve (its cut-in, 29.9 bar, and its share, 0.4, are assumed; a forum's 25.5 and 26.9 bar, too weak to take, lie below it), and the arms' lengths and pivots. The form gives 78 bhp in the catalogue without saying how
it was measured, on the same page as a long-duration camshaft; the file has the databases' 76.

## The name

La Briciola was searched on the web on 29 December 2026 as a car, a maker and a nickname, in Italy and abroad: no car, maker or
nickname of a car was found under it.
