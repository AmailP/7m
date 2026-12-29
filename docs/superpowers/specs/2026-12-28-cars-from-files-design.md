# Cars from files: a car is a folder

Design note, 28 December 2026, read on main d0d5a8c2. Stage 1 is built; the excerpt shows the form
as built, and "Stage 1 as built" what turned out otherwise. What was not looked at is marked
"not checked".

## The aim

A car is a folder with two files: `car.ron`, what it is and how it drives, and `<key>.glb`,
how it looks. The game reads every folder at its start. It drives any car made of the kinds
of parts the physics knows, and its code names no car. The six cars drive exactly as today.

## Today

- The physics already runs on one set of figures, `CarParams`. The six cars' figures are
  built by about 6,000 lines of code (`crates/m7-physics/src/cars/`), read by the compiler.
- The names, engines, camera, sound, options and drawer rows of a car are a second
  description in the game (`crates/m7-app/src/cars/`), with small functions in it.
- The model files are compiled into the game (`model_files.rs`).
- Car names stand in the game's code in the car table, the model contract, the parked cars,
  the cloth roof, the sound and road tools, the option texts and the tuning server's texts.

## The folder

```
assets/cars/
├─ piera/
│  ├─ car.ron
│  └─ piera.glb
├─ bus/
│  ├─ car.ron
│  └─ bus.glb
└─ ...
```

The folder's name is the car's key. The game looks in the player's folder
(`cars` beside its setups), then beside the program or in its package, as it does for the world. A
folder of the player's with the key of one of the game's cars stands in its place.

## `car.ron`

RON is the notation of the rule files; it takes comments, so every figure keeps its basis
beside it. An excerpt of la Piera, with her figures of today:

```ron
(
    format: 1,
    // (name and order: stage 2)
    physics: (
        wheelbase: 1.840,               // database
        track_front: 1.121,
        track_rear: 1.135,
        chassis: (
            nodes: [("LC", (0.920, 0.130, 0.200)), /* ... */],   // one side; the other is its mirror
            members: [Pair("LC", "FR", Main), /* ... */],
            masses: [Both("EM", 40.0, "engine"), Driver, /* ... */],
            driver: (seat: Left, label: "driver", on: [At("SB_l", 20.0), At("TM", 20.0), /* ... */]),
        ),
        front: (
            suspension: TransverseLeaf(
                wheel_centre: (0.920, 0.2373, 0.5605),
                leaf_rate: 8274.049586776859,   // 3 leaves 45 x 4.5 mm, mounts 400 mm apart: assumed
                // ...
            ),
            static_camber_deg: 0.5,
            static_toe_in_deg: 0.1,
            springs: (/* dampers and stops */),
        ),
        rear: (suspension: SemiTrailing(/* ... */)),
        engines: [(
            id: "0.5", name: "499.5 cc twin / 18 CV",
            wot: [(0, 16.0), (500, 20.0), /* ... */ (3500, 31.0), /* ... */],   // rpm, Nm
            inertia: 0.05, idle_rpm: 850, limiter_rpm: 5000,
        )],
        gearbox: (ratios: [3.700, 2.067, 1.300, 0.875], reverse: 5.14, final_drive: 5.125),
        drive: (axle: Rear, diff: Open),
        brakes: (front_max: 382.5, rear_max: 265.625, handbrake_max: 649.74, handbrake_axle: Rear),
        tyres: [(key: "radial", /* ... */), (key: "cross-ply", /* ... */)],
        aero: (cda: 0.6668850000000001),    // 0.46 (estimate) x 1.44975 m2 (front view)
        steering: (rack_travel: 0.043, rack_per_rad: -0.005474930042361199, tau: 0.03),
    ),
    game: (/* camera, sound, options, drawer rows, parking */),
)
```

- **The file has the figures the physics uses.** A figure that was worked out from others
  has its working in the comment. The general formulas (a coil's rate from its wire, a leaf
  spring's from its leaves) stay in the code, and a test works the commented figures out
  again where the car's tests do so today.
- **A field with a sensible default may be left out**; the default is the same for every car.
- **What a choice changes is a named law with its figures in the file**: tyre pressure
  (`inflation: (radial: Air(...), grip: (cornering_exponent: 0.4, ...))`), a spring set through its lever, a bar inside a
  beam. The laws are in the code by what they do. A new car picks among them.
- **A new kind of part is code**, as a new suspension is today; it then belongs to every car.

## The rest of a car, in `game:`

| What | In the file |
|---|---|
| Name, order, engine names, tyre set names | words |
| Camera behind, sound of the engine, full turn of the steering wheel | figures |
| Options (paint, roof, tyres, gear changes) | the kind of option, its words, its default, its flag, and the key it is saved under today, so saved choices stay |
| Drawer rows it adds, hides or gives another range | the law or field each sets, its range and its words |
| Self-test | which of the general drives it does (launch, slalom, brake, bump, kerb, gearbox, 4x4) and the figures they are held to |
| Parking at the roadside | how often, in which colours, beside which others |

The model file says the rest already (the driver's eye, dials, lever, rods, lamps). The
parts a car must have are read from the car: a model with a speedometer needle states its
scale, a car with an axle beam needs its node. The cloth roof's shape and the "draw every
link" switch move into the model files that have them.

The vehicles that are only parked get the same folder with no `physics`.

## Starting

The game reads and checks every folder. A car with a fault is left out, and the game says
which file, which field and what is wrong; the other cars drive. With no car left it stops
and says so.

> `cars/piera/car.ron, line 41: rear suspension: spring_node "SQ" is no node of the chassis`

Model and physics are checked against each other as today: wheels within 5 mm, one lever
position per gear. The packages carry the `cars` folder. The browser version loads the same
files with its page.

## Exactly the same

The six files are written by a program from today's code, not by hand.

1. **Every figure, bit for bit.** Tried on 28 December: all 3,911 decimal figures of the six
   cars come back from RON text with the same bits. The game's JSON reader changes 49 of
   them, the other reason for RON. A test holds each file against the code's car, for every engine,
   tyre set and seat, before the code's car is deleted.
2. **The same drive.** The self-test's output, saved before, is the same after, apart from
   wall-clock times. La Scheggia's recorded trace passes as recorded.
3. **The same setups.** Every saved setup and every drawer row gives the same figures.
4. **No name left.** A test reads the game's code and fails on any car's name.
5. **A car without a build.** A test puts a seventh folder, a copy under a made-up key,
   beside the six, and the game lists it, drives it and draws it.

Tests may name the cars they are about. The cup hatchback's road trim, which only the tests
drive, becomes a file of the tests.

About 1 figure in 8 (466) is long, as `0.6668850000000001` is: the last digit is part of
"the same". It can be rounded later, one car at a time, as a change of its own.

## Stage 1 as built

- **Order counts.** The physics adds masses and members up in the file's order, and another order
  gives other last digits. So they are lists, in the order the code had.
- **All or nothing until stage 2.** The code still lists the six cars, so a car with a faulty or
  missing file stops the start instead of being left out.
- **The start reads the files first**, before `--help`, whose text lists each car's tyres.
- **A tyre set says how it is fitted**: at its own usual pressures, or keeping the present ones.

## The stages

Each stage merges and can ship alone.

1. **The physics from files.** The reader in `m7-physics`, the six `car.ron` with their
   figures and their bases, proofs 1 and 2; then the 6,000 lines go. It touches one file of
   the open branch `cars-outline-from-model` (three lines).
2. **The rest of the car, and the models, from files.** The car list comes from the
   folders; options, drawer, sound, camera and self-test from `game:`; packages and browser
   version; proofs 3 and 5. It follows `cars-outline-from-model` and `car-lights`, which
   change the same code.
3. **The last names.** Parked cars, cloth roof, tools, help and the tuning server; proof 4;
   "Adding a car" in `AGENTS.md` rewritten as adding a folder.

`serde` and `ron`, both already in the game, become dependencies of `m7-physics`: its tests
drive the cars, so they read the files there.

## My calls

- One file per car for physics and the rest, rather than two: one place to look.
- The game's program needs its `cars` folder beside it. Today the program alone starts.
- The keyboard's steering is scaled to la Scheggia's full lock today; that figure moves to
  the keyboard's own file, the same to the bit.

## Not checked

- How long the browser version takes to load the files.
