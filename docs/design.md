# 7m: Parking Lot Drift: design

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

- `crates/m7-physics`: pure library. Depends on `nalgebra` only. `f64` throughout. No
  Bevy, no I/O, deterministic.
- `crates/m7-app`: the game (binary `7m`), Bevy front end: window, HUD, input, contacts,
  cones, setup drawer, telemetry, force feedback. Depends on `m7-physics`.
- `crates/m7-mcp`: stdio MCP server that relays setup-tuning tools to a running game over
  its local control channel (opened only with `--control`).

## Coordinates and units

SI units. Right-handed, **X forward, Y up, Z right** (matches Bevy's Y-up). Chassis frame
origin: on the ground plane, mid-wheelbase, on the centreline, at design ride height. The
ground is a height field (`Terrain`): flat asphalt with raised islands, kerbs, speed bumps
and a loading platform.

## Vehicle data (all in `CarParams::roadster()`)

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

## Physics model

### 1. Frame FEM (`frame`, `fem`)

- 3D Euler–Bernoulli beam elements, 2 nodes × 6 DOF, 12×12 stiffness and mass matrices.
- A hand-authored, left/right-symmetric tubular spaceframe: 50–70 nodes, 130–180 steel
  tubes (nose frame, engine bay, footwell and scuttle, cockpit sides, transmission tunnel,
  rear bulkhead, rear suspension bay, roll hoop). Riveted panels are represented as
  equivalent thin diagonal braces.
- Named nodes for every suspension pickup, spring top mount, engine and diff mount and the
  steering rack.
- Lumped masses at nodes (engine and gearbox, driver, diff, fuel, battery, radiator,
  body) so that the sprung mass, CG and weight distribution hit the targets.
- At start: assemble K and M, solve the generalised eigenproblem, discard the 6 rigid-body
  modes, keep the lowest elastic modes (default 6, capped at 150 Hz), mass-normalised.
  Sprung mass, CG and inertia tensor come from M.
- Checked by tests: bare frame mass 45–85 kg, torsional stiffness between the axle planes
  1500–6000 Nm/deg, exactly 6 rigid-body modes, symmetry.

### 2. Chassis dynamics (`chassis`)

Mean-axis floating frame: nonlinear 6-DOF rigid body (position, unit quaternion, linear
and angular velocity) plus modal coordinates `q_i` with
`q̈_i + 2 ζ ω_i q̇_i + ω_i² q_i = φ_iᵀ f` (ζ ≈ 0.03). `f` collects every nodal force:
suspension link reactions, spring / damper / anti-roll bar mounts, engine and diff mount
reactions, gravity. Inertial coupling between elastic and rigid motion is neglected.

Pickup positions used by the suspension include the modal deflection
`r_p = r0_p + Σ φ_i(p) q_i`, so frame twist changes wheel loads and geometry.

### 3. Suspension (`suspension`): linkage with massless links

Each unsprung assembly is a rigid body located by pin-ended links to chassis pickups:

- **Front corner (×2)**: upright with 5 links (lower wishbone, upper wishbone, tie rod
  whose inner end moves with the steering rack); 1 generalised coordinate (wheel travel).
  Coil-over from the lower wishbone to the frame. The anti-roll bar couples left and right.
- **Rear de Dion (×1)**: axle tube carrying both rear wheels, located by an A-frame and
  two radius arms; 2 generalised coordinates (heave, roll). Two coil-overs.

Per derivative evaluation and assembly: Newton-solve the pose from the link-length
constraints (warm-started), get velocities from the same Jacobian, then a Newton–Euler
balance of the assembly with the link axial forces and generalised accelerations as
unknowns. Link forces go back to the chassis pickups (rigid wrench + modal forces). Camber
gain, roll centres, anti-dive, jacking and bump steer all come from the geometry.

### 4. Tyres (`tyre`) and ground contact (`car`, `terrain`)

Pacejka Magic Formula (MF 5.2-style subset), combined slip with cosine weighting, load
dependent peak friction and cornering stiffness, aligning moment via pneumatic trail,
camber thrust, rolling resistance. Road-legal track-day semi-slick parameters: peak μ
1.30–1.45 at nominal load, peak slip angle below 12°, progressive fall-off to 82–92 % of
peak at 30°, rear clearly stiffer and grippier than the front (all checked by tests).
Transient: contact-patch slip states (relaxation-length behaviour at speed) in a form that
stays well posed down to standstill.

Vertical contact is an enveloping model: radial elements across the tread and around the
contact patch sample the terrain height field, so kerbs, bumps and drop-offs load the tyre
progressively. Underbody points give a penalty contact (the HUD shows SCRAPE).

### 5. Engine and driveline (`engine`, `driveline`)

- WOT torque table vs rpm; closed-throttle friction and pumping; throttle → manifold
  first-order lag; butterfly part-throttle airflow; idle controller; fuel-cut limiter.
- Clutch, LSD and brakes are **saturated constraint torques**: the torque that would bring
  the relative speed to zero over a few ms, clamped to the current capacity, solved
  together by projected Gauss–Seidel. No stiff friction curves, no chatter at zero speed.
- Automatic clutch (default) with anti-stall and launch slip; a clutch pedal overrides.
  Sequential shifts with a torque cut and an automatic blip on downshifts.

### 6. Integration (`integrate`, `car`)

One flat state vector, classic RK4, fixed step 1 ms. Quaternion renormalised after each
step. `Car::step` is the only mutator. The app runs the physics in a fixed-timestep
accumulator at 1 kHz independent of the frame rate.

## Tests

`cargo test --release --workspace`. The physics tests cover the beam element against
closed forms, the frame (rigid modes, mass, stiffness, symmetry), RK4 convergence order,
tyre curves (symmetry, peak μ, fall-off, friction ellipse, transient), engine power,
driveline (brakes hold at zero speed, open vs locked diff, shifts, clutch take-up),
suspension kinematics against finite differences, terrain contact (kerbs, bumps,
platforms), and whole-car behaviour: settling and weight distribution, 0–100 km/h in
4.2–5.8 s, 100–0 km/h in 32–42 m, lateral grip 0.95–1.3 g, top speed 190–215 km/h,
60 s of abusive inputs without NaN, flex changing diagonal load transfer, and a set of
drivability tests (scripted "pad" and "clumsy" drivers) that require power oversteer to
be available but progressive and catchable.

Tuning to meet a test changes physical parameters, never adds fudge factors.

## App (`m7-app`)

- Parking lot ≈ 200 × 120 m: painted bays and arrows, raised islands with square kerbs
  (dropped kerb at one end of the long ones), low kerb strips, speed bumps, a loading
  platform with a ramp, light poles, shrubs, blocky parked cars, a cone slalom and a cone
  circle. Cones are knockable app-side rigid bodies; poles, shrubs and parked cars push
  back through penalty contact.
- Car: flat-shaded low-poly roadster body (nose, cycle wings, rear wings, roll bar,
  driver's helmet), wheels, visible suspension links. Body solid / translucent / frame
  only; frame tubes drawn deformed and coloured by strain, exaggeration ×1 / ×20 / ×100.
- Skid marks, tyre smoke, synthesised engine and tyre sounds.
- Cameras: chase, cockpit, orbit, top-down.
- HUD: tacho, speed, gear, g-g dot, tyre-load bars, frame twist, pedal bars, SLIDE and
  SCRAPE tags, help overlay.
- Input: keyboard and gamepad through an input-shaping layer (speed-sensitive steering
  rate, optional aids); steering wheel and pedals mapped 1:1 with force feedback.
- Setup drawer (egui), telemetry plots with a 5-minute replay, the drive recorder
  (`telemetry.csv`), and the optional control channel for `m7-mcp`.
