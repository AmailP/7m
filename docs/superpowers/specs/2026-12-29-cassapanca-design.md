# La Cassapanca, the estate

Design note, 29 December 2026. Key: `cassapanca`. Trade word: familiare.

A long square five-door estate of the 1980s, an original design inspired by the rear-drive estates of its period: a four-cylinder in line in
front, lengthways, five-speed gearbox, struts in front, a live axle on trailing arms with coils and a Panhard rod behind, discs all round.

## The version

One car throughout: model year 1987, the North American car with the 2.3 litre injected engine (85 kW at 5400 rpm, 185 Nm at 2750 rpm), the
five-speed gearbox, the 3.31 axle, power steering and 185 R14 tyres. Its owner's manual gives dimensions, weights, engine, every gear,
pressures and wheel alignment in one place, which no other year or market does as completely.

## The frame

What the drawn car is built on. Millimetres; the car as she stands with the driver aboard and a full tank.

| | mm | basis |
|---|---|---|
| Wheelbase | 2650 | owner's manual |
| Track, front / rear | 1430 / 1360 | owner's manual |
| Length | 4840 | owner's manual; bumpers of this market, the European ones make 4790 |
| Width, height | 1710, 1460 | owner's manual |
| Overhang, front / rear | 970 / 1220 | the 2190 beyond the wheelbase, in the proportions of a side view (955 / 1205 on the shorter bumpers, on which it reads 2 cm long): estimate |
| Clearance at full load | 120 | owner's manual |
| Sill's underside, driver only | 235 | side view: estimate |
| Tyre | 185 R14, outside diameter 650, section 188 | tyre maker's table |
| Rim | 5.5 x 14, offset 20 | parts catalogue |
| Wheel centres above the ground, front / rear | 301 / 304 | the tyre's radius less its sag under the corner's load: worked out |

In the chassis frame (X forward, Y up, Z right; origin on the ground, mid-wheelbase, on the centreline):

| | X | Y | Z |
|---|---|---|---|
| Front wheel centre | 1.325 | 0.301 | 0.715 |
| Rear wheel centre | -1.325 | 0.304 | 0.680 |
| Foremost point | 2.295 | | |
| Rearmost point | -2.545 | | |

For the dials: fuel is cut at 6200 rpm (owners' measurement), and she reaches 179 km/h, 187 with the stronger engine.

## The mechanics

Every figure stands in `assets/cars/cassapanca/car.ron` with its basis beside it. What carries the car:

- **In front** struts, coils of 13.9 kN/m (measured by an enthusiast on a 1992 estate), a 19.5 mm anti-roll bar.
- **Behind** a live axle on two trailing arms, torque rods and a Panhard rod, a kind of its own in the physics (`PanhardAxle`): the older
  live axle on four links (`FourLink`) is held sideways by slanted upper arms, this one by the rod alone. The coils stand on the arms behind
  the axle, the dampers ahead of it (424, 568 and 692 mm from the arm's pivot to damper, axle and spring: measured by an owner).
- **Engines** 2.3 of 85 kW, her own, and the European sister's 96 kW. **Tyres** 185 R14, her own, and 185/70 R14.
- **Brakes** discs all round, the rear ones behind a valve that holds their pressure back from 50 bar on (workshop manual, the estate from 1977).

Weak or open, and flagged in the file:

- whether these estates had an anti-roll bar behind (sources disagree: none fitted). In front 19.5 mm, which a parts seller lists for the
  ordinary estate of the two years after hers;
- the rear springs: 102 lb/in measured, 120 in a catalogue, 155 in a forum. The measured ones are taken: the softest of
  the three, inside the 90 to 115 an owner's page gives for the family: at the full 1950 kg
  her right rear bump stop is touched;
- what the rear brakes' valve lets on above its 50 bar: the workshop manual says that the rear's pressure then rises more slowly than the
  front's, not by how much. 0.4 of the rise is assumed, as on the other cars. (The rule that works out the cut-ins of the cars without a published one, both
  axles at the grip together at 0.85 g, would give her 54.3 bar, 9 % over the manual's.)
- the drag coefficient: 0.45, the figure given for the estate (reference tables); two others have 0.40, with which she would reach about
  186 km/h (by hand);
- the give of the axle's bushes, which adds to the real car's roll stiffness, is left out;
- estimates: every joint's place but those along the arm, the dampers, the weight of each part, the tyres' forces.

## Results

Run on 30 December 2026. From `tests/cassapanca.rs`, on 185 R14 with the driver alone unless said. The weight is set, by the shell; nothing else was set to a
published figure.

| | she gives | published | |
|---|---|---|---|
| Weight with driver and full tank | 1451 kg | 1376 at the kerb (owner's manual) + 75 | set: the shell is the remainder |
| On the front wheels | 50.3 % | about 55 for the family (forum) | from the list of parts |
| Height of the mass centre | 0.56 m | 0.51 follows from a figure for the saloon | from the list of parts |
| Top speed | 179 km/h, in fourth | 171 to 180 (tables without a source); 174 (maker's claim at second hand, body not said) | inside the tables, 5 over the claim, with the drag coefficient of 0.45 |
| 0-100 km/h, a driver's changes of 0.84 s | 12.8 s | 12.0 to 13.0 (tables without a source); more than 13.5 with an automatic (named road test) | inside the tables |
| 0-100 km/h, the game's quick changes | 12.0 s | the same | |
| Turning circle | 10.5 m | 9.8 between kerbs (owner's manual) | miss, wider by 0.7: the lock is the service manual's, and gives 10.3 to 10.4 by hand wherever the joints stand |
| 1000 rpm in fifth | 43.8 km/h, on 185/70 41.4 | 42.0 (owner's manual, tyre not named) | 4 % over, on 185/70 1.4 % short |
| Clearance at 1950 kg | 150 mm | 120 (owner's manual) | miss: the points under her are estimates, exhaust and axle are not among them |
| Top speed, 0-100 with the 96 kW engine | 187 km/h, 12.1 s | 180 km/h, 11.4 s for the estate with the 129 PS engine before it (table without a source) | 7 km/h over, 0.7 s slower |
| 100 to 0 km/h | 45.3 m, the front wheels and one rear locked | 39.1 m (named road test of 2009; the car's year, tyres, load and anti-lock brakes not said) | miss, 6.2 longer: see "What makes her stop longer"; pressed slowly, a front wheel locks first, at 0.93 g |
| Circle of 40 m: grip, understeer, roll | 0.69 g, 1.3 deg/g, 11.0 deg/g | none found | she rolls more than our estimate for the kind (5 to 10) |
| Ride, front and rear | 0.98, 1.50 Hz | none found | |
| Body slip after lifting off at 0.5 g | 3.1 deg | none found | she stays on the road |

What makes her stop longer. A period road test of 1975 has a saloon of her family at 180 ft from 60 mph (read as a search's extract, not
on its page), which is 58.8 m from 100 km/h by the square of the speed: beside it she stops 13.5 m shorter. Against the 39.1 m of 2009 she is 6.2 longer.
At full pedal, from the run:

| | Grip there is (peak, by the load) | Used |
|---|---|---|
| Front, the more loaded wheel, locked | 0.95 to 0.98 | 0.80 to 0.82 |
| Front, the other, locked | 0.98 to 1.00 | 0.82 to 0.85 |
| Rear, the more loaded wheel, turning | 1.08 to 1.12 | 0.81 to 1.12 |
| Rear, the other, locked | 1.10 to 1.14 | 0.93 to 1.05 |

Stops from 100 km/h with one thing changed at a time, the shortest over 36 pedals, dry, the driver alone
(30 December 2026; trials, nothing of them is in her file):

| Changed | None locked | With a wheel locked |
|---|---|---|
| Nothing | 49.8 m | 45.2 m |
| A valve that lets nothing on beyond 34 bar, the saloon's pressure | 52.4 | 53.0 |
| No valve, the rear brakes at 0.45 of the front's, near what the loads ask for | 48.1 | 45.0 |
| Tyres with 10, 20, 30 % more grip | 47.2, 44.9, 43.9 | 41.6, 38.4, 35.1 |
| Grip that does not fall with the load | 52.6 | 43.1 |

- **The brakes carry at most 1.6 of the 6.2 m.** They bring all four tyres near what they have; with no valve and any fixed share of the
  rear brakes from 0.2 to 0.8, the best on a steady pedal is 43.7 m.
- **The tyres carry the rest.** With 10 % more grip she stops in 41.6 m, with 20 % in 38.4: the tested 39.1 m ask for about 18 % more than the
  1.05 at 3000 N she has, which is an estimate for a radial 185 R14 of her years.
- Her load was not varied: the test's is not said.
- **The tested figure** is the comparison's best, a mean of 1.0 g. A test of 2009 is made on tyres sold long after hers. The magazine's
  two pages do not say which, nor the year, the load, the state of the brakes or whether the car had anti-lock brakes. So it stands beside her
  and holds nothing.

What kind each published time and speed is:

- **Named road test.** One of the estate was found: a magazine's comparison of old estates in 2009, read on the magazine's own pages. Its car
  had the 115 PS engine and a three-speed automatic with overdrive; its year and tyres are not said. It gives 39.1 m from 100 km/h. Of the sprint
  it says only that she is slower to 100 km/h than a rival with 13.5 s: a floor for the automatic, which holds nothing for five speeds.
  An older test, of 1980, is quoted in a forum: 14.2 s to 60 mph for the family's car with an earlier engine, body not said. It is not held
  against her.
- **Maker's claim.** 174 km/h, which a forum calls the maker's; body not said, the maker's own page not seen.
- **Tables without a source.** For the estate with her engine or its near twin: 172 km/h and 13.0 s to 100 km/h; 180 and 12.0; 174 and
  12.2, with 11.8 s to 60 mph; a buyer's guide has 171 and 13. The first two say five speeds. An owner's page has 10.1 s to 60 mph for the last years'
  cars, far from the rest. The third and the guide were read through a search index alone.
  For the stronger engine: an enthusiast's page.

So no named road test gives a sprint to hold her to.

Her roll is more than any other car's here but la Gipippa's (about 14.6 deg/g). No source was found that gives a figure for it, or that settles whether she had a bar behind.
It follows from the file's figures: by hand 10.9 deg/g, 9.2 on springs and bar and 1.7 on the tyres. It comes from the soft measured
springs, no bar behind, a mass centre 0.56 m up over a front roll centre at 73 mm, and the give of the axle's bushes left out. A bar of 15
or 16 mm behind, which owners report, would make it about 9 (by hand), a mass centre at 0.51 m the same.

## A loaded boot

The file's rows and options change springs, bars, pressures, tyres and engines; none of them adds a mass. Proposed for later: an option
that puts a load aboard after the springs are set, the way a passenger is put aboard (`FrameDef::aboard`). `tests/cassapanca.rs` loads her
that way to her full 1950 kg.

## The name

La Cassapanca, the chest with a lid that is also a bench: long, square, plain, and everything goes inside. Searched on the web on 29
December 2026 as a car, a maker, a coachbuilder and a nickname, in Italian and English: every result is the piece of furniture. Free.
