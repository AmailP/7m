//! The bus: a forward-control, rear-engined bus of the 1960s with a row of side windows,
//! an original design inspired by the window buses of its period. Steel body welded to a
//! floor reinforced by two longitudinal rails and crossmembers (a unibody with a ladder
//! in its floor); the cab over the front axle, a passenger compartment with three benches
//! behind it, the engine under the rear deck. An air-cooled 1.5 litre flat four behind
//! the rear axle with a transaxle ahead of it: four forward speeds, all with synchromesh,
//! the final drive and an open differential in one casing bolted to the body. Rear: swing
//! half-axles (each tube pivoting at the casing) with spur reduction gears in the hubs,
//! located fore and aft by trailing spring plates on transverse round torsion bars.
//! Front: two transverse tubes, one above the other, each carrying a pack of laminated
//! torsion leaves; on each tube's ends a trailing arm, the arms carrying the kingpin
//! carrier on pins (a parallelogram); an anti-roll bar between the lower arms. Hydraulic
//! drums on all four wheels without a servo; a steering box with a drop arm, a drag link
//! and a swing lever to the track rods. Telescopic dampers all round.
//!
//! # Measurements and where they come from
//!
//! Source kinds: **manual** = the maker's owner's manuals for the 1964 and 1966 model
//! years (technical data pages; three editions, read as scans); **database** = a
//! published specification database (period factory figures as listed there);
//! **reference** = a general reference work; **parts** = a parts catalogue or listing
//! (aftermarket); **forum** = an owners' forum post (weak); **derived** = computed here
//! (formula at the value); **estimate** = from geometry, component masses or physics
//! (basis at the value); **assumed** = no source found, a typical value for the kind of
//! part, flagged. The model year modelled is 1966 (the 1965 change to the 44 PS engine,
//! the 4.375 final drive and 7.00-14 tyres).
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, width, height | 4280, 1750, 1925 mm (unladen; 1940 mm in the 1964 manual) | manual, database |
//! | wheelbase | 2400 mm | manual, database, reference |
//! | track front / rear | 1375 / 1360 mm | manual |
//! | ground clearance | 225 mm unladen (200 mm loaded) | manual |
//! | overhangs | 1.00 m front, 0.88 m rear | estimate (the game's parked model of the same size) |
//! | turning circle | about 12 m | manual, database |
//! | steering | cam-and-lever box (a rolling stud on a worm), 2.8 turns lock to lock, a hydraulic steering damper (not modelled) | manual |
//! | unladen mass | 1150 kg ready to drive with the driver (the 9-seat window bus; the manual's figure includes the driver) | manual (the driver's inclusion as relayed second-hand: weak), database |
//! | gross mass, payload | 2070 kg, 920 kg; axle limits 950 kg front, 1150 kg rear | manual |
//! | weight distribution, CG height | from the component masses below (no published axle load found) | estimate |
//! | engine | 1493 cc flat four, bore × stroke 83 × 69 mm, compression 7.5; 44 PS DIN (32.4 kW) at 4000 rpm | manual |
//! | peak torque | 102 Nm (10.4 mkp) at 2000 rpm (a database gives 100 Nm at 2000) | reference; database |
//! | torque curve beyond the two published points | the shape of period curves of a small single-carburettor pushrod engine | estimate |
//! | rev limit | none fitted, no maximum found (one period magazine calls the engine governed, with no speed): torque fades from 4600 rpm | assumed |
//! | firing order | 1-4-3-2, evenly every 180 deg | manual |
//! | gearbox | 3.80, 2.06, 1.22, 0.82, reverse 3.88; synchromesh on all forward gears | manual (ratios); synchromesh assumed (general knowledge, not checked) |
//! | final drive, hub reduction | 4.375 crown wheel and pinion, 1.26 spur gears in the hubs (overall 4.52 in top) | manual |
//! | hub gears' centre distance | 75 mm: the half shaft enters the hub's gear case that far above the wheel centre | assumed (no figure found; 19/24 teeth would give 1.263, with a 3.5 mm module 75 mm: arithmetic, not a source) |
//! | top speed | 105 km/h (110 km/h in a database) | manual; database |
//! | climbing ability at the gross mass, per gear | 28 %, 14.5 %, 7.5-8 %, 4-4.5 % | manual |
//! | acceleration | no period road test with times found for this engine | (none) |
//! | tyres | 7.00-14 cross-ply, 8 ply rating, on 5 J × 14 rims | manual |
//! | tyre pressures | 2.0 atü front, 2.3 atü rear up to three quarters of the payload (2.8 at full load) | manual |
//! | tyre forces | own estimates for a period light-truck cross-ply, see `tyre` | estimate |
//! | brakes | hydraulic drums all round, no servo; front with two wheel cylinders each (two leading shoes) | manual (kind), parts (two cylinders) |
//! | drum diameter | 250 mm front and rear (a 1967 listing gives 249.9 mm; a reference gives 230 mm without a year) | parts (weak); rear assumed equal |
//! | shoe width | 55 mm front, 45 mm rear | parts |
//! | front wheel cylinders | 25.4 mm | parts |
//! | rear wheel cylinder, master cylinder, pedal ratio, shoe factors | see `brake_hw` | assumed |
//! | handbrake | lever and cables to the rear drums, the drums on the wheels' side of the hub gears | manual (kind); the shared estimated linkage (`driveline::handbrake_hw`); the drums' place general knowledge |
//! | drive efficiency | 0.936 in every gear: one gear mesh, the bevel final drive, the hub gears | estimate (textbook ranges per stage, see `DRIVELINE_EFFICIENCY`) |
//! | front torsion leaves | two packs of 9 leaves (one per tube), anchored at the centre | parts |
//! | front spring rate | 1.49 Hz unladen, 19.6 kN/m at the wheel: the rear's 1.71 Hz over 1.15 | estimate, the car's weakest figure (no leaf dimensions, rate or laden height found; a textbook ride guideline, see `FRONT_RIDE_HZ`) |
//! | leaf section | 25 mm wide (assumed), about 4.2 mm thick (derived from the rate) | assumed / derived |
//! | front arms | 0.28 m long, level at rest, tubes 0.20 m apart | estimate (no drawing found) |
//! | kingpin | inclination 4°20', caster 2°30' (the earlier bus's figures); 0 toe unladen | forum-grade enthusiast site for the angles (weak, earlier years); manual (toe) |
//! | front anti-roll bar | on the lower arms | manual (fitted); 15 mm and its length assumed |
//! | rear torsion bars | 590 mm long, 29 mm diameter | parts (length); parts (diameter, one retailer: weak) |
//! | spring plates | 0.45 m from the bar to the hub | estimate (no figure found) |
//! | swing axle joints | 0.10 m either side of the centreline | estimate (the side gears' centres in a transaxle of this size) |
//! | dampers | telescopic, double-acting; rates assumed | manual (kind) |
//! | body torsional stiffness | about 6000 Nm/deg | assumed (no figure found) |
//! | drag coefficient | 0.44 | reference (a 1949 wind-tunnel test of a 1:10 model of the production shape; 0.45 in another edition) |
//! | frontal area | 2.98 m² | estimate (sections of the front view, see `frontal_area`) |
//! | fuel tank | 40 l, above the gearbox in the engine bay | manual (capacity); place assumed |
//! | battery | 6 V, 77 Ah, in the engine bay | manual (rating); place assumed |
//! | suspension geometry | from the dimensions above and the layout of the kinds | estimate |
//!
//! # Simplifications
//!
//! - Front: the arms' pins and needle bearings are ideal joints; the two leaf packs (one
//!   per tube) act as one linear torsion spring on the lower arm (exact for equal and
//!   parallel arms, which turn through the same angle); the leaves' rubbing on each other
//!   is left out. The steering box, drop arm, drag link and swing lever are a rack moving
//!   the track rods' inner ends sideways at the swing lever (the box's own ratio curve
//!   and the steering damper left out).
//! - Rear: the spring plate is free sideways (its root a ball joint) and rigid otherwise;
//!   the tube's inner joint is a ball. The torsion bar's reaction reaches the body as a
//!   force at its housing's node; the couple it also puts on the floor (a twist of the
//!   frame) is left out; the same holds for the front leaf packs' reaction at the lower
//!   tube's end (the rigid body takes the full moment). The hub gears' reaction is applied on the assembly as a pure
//!   torque about the wheel's axis; the rotating parts' share of energy as the assembly
//!   swings is left out (as for the other kinds).
//! - Body: a coarse equivalent beam frame mirrored left to right: the side doors' opening
//!   on the right is not cut (the panel below the windows is kept on both sides).
//! - Tyres: one set of force laws; only the radial rate follows the pressure.
//!
//! Every coordinate below is in the chassis frame (X forward, Y up, Z right; origin on
//! the ground, mid-wheelbase, centreline); right-hand points are mirrored.

use crate::axle::{Axle, Suspension, SwingAxle, TwinTrailingArm};
use crate::cars::saloon::MassItem;
use crate::driveline::{
    BrakeParams, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive,
};
use crate::engine::EngineParams;
use crate::fem::Material;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Wheelbase and tracks [m] (manual).
pub const WHEELBASE: f64 = 2.400;
pub const TRACK_FRONT: f64 = 1.375;
pub const TRACK_REAR: f64 = 1.360;
/// Overall length, width and unladen height [m] (manual, 1966).
pub const LENGTH: f64 = 4.280;
pub const WIDTH: f64 = 1.750;
pub const HEIGHT: f64 = 1.925;
/// Unladen ground clearance [m] (manual): the lowest point, the front beam's lower tube.
pub const GROUND_CLEARANCE: f64 = 0.225;
/// Overhangs [m] (estimate: the game's parked model of the same size).
pub const OVERHANG_FRONT: f64 = 1.00;
pub const OVERHANG_REAR: f64 = 0.88;
/// Unladen mass ready to drive with the driver [kg] (manual: the 9-seat window bus), the
/// driver in it [kg], and the payload to the gross mass (manual: 2070 kg).
pub const UNLADEN_WITH_DRIVER: f64 = 1150.0;
pub const DRIVER: f64 = 75.0;
pub const GROSS: f64 = 2070.0;

/// Published figures for the tests: top speed (manual), turning circle (manual),
/// climbing ability at the gross mass in each gear (manual; the lower ends of its ranges).
pub const TOP_SPEED_KMH: f64 = 105.0;
pub const TURNING_CIRCLE: f64 = 12.0;
pub const CLIMB_PERCENT: [f64; 4] = [28.0, 14.5, 7.5, 4.0];
/// Published engine figures: 32.4 kW (44 PS DIN) at 4000 rpm (manual), 102 Nm at 2000 rpm
/// (reference).
pub const POWER_KW: f64 = 44.0 * 0.73550;
pub const POWER_RPM: f64 = 4000.0;
pub const TORQUE_NM: f64 = 102.0;
pub const TORQUE_RPM: f64 = 2000.0;
/// Bore and stroke [m] (manual).
pub const BORE: f64 = 0.083;
pub const STROKE: f64 = 0.069;

/// Young's and shear modulus of spring steel [Pa].
pub const G_SPRING_STEEL: f64 = 79.3e9;

// ---- Tyres ---------------------------------------------------------------------------

/// 7.00-14 cross-ply (manual): section width 7.00 in; section height taken as 0.90 of it
/// (period cross-plies 0.88-0.95; assumed); unloaded radius (14 in rim + two section
/// heights) / 2.
pub const TYRE_WIDTH: f64 = 7.00 * 0.0254;
pub const TYRE_RADIUS: f64 = (14.0 * 0.0254 + 2.0 * 0.90 * TYRE_WIDTH) / 2.0;
/// Inflation pressures [bar]: 2.0 atü front, 2.3 atü rear (manual, up to three quarters of
/// the payload), 1 at = 0.981 bar.
pub const PRESSURE_FRONT: f64 = 2.0 * 0.981;
pub const PRESSURE_REAR: f64 = 2.3 * 0.981;

/// Radial rate at a pressure [N/m]: the repository's law (proportional to pressure and to
/// √(width × outside diameter), from the hatchback's derived 145/80 R13 rate), as the
/// cup hatchback and the saloon use it. A radial's law used for a cross-ply with an 8 ply
/// rating, whose stiffer carcass carries more of the load itself: likely a little soft
/// (assumed).
pub fn k_radial(pressure: f64) -> f64 {
    crate::cars::cup_hatchback::k_radial(pressure, TYRE_WIDTH, TYRE_RADIUS)
}

/// Mean static corner loads with the driver [N] (from the masses below; the rest test
/// prints the model's and checks them within 2 %). They set the design wheel-centre
/// heights: the unloaded radius less the tyre's deflection under them.
pub const FRONT_CORNER_LOAD: f64 = 2560.0;
pub const REAR_CORNER_LOAD: f64 = 3071.0;

/// Design wheel-centre heights [m].
pub fn wheel_centre_front() -> f64 {
    TYRE_RADIUS - FRONT_CORNER_LOAD / k_radial(PRESSURE_FRONT)
}
pub fn wheel_centre_rear() -> f64 {
    TYRE_RADIUS - REAR_CORNER_LOAD / k_radial(PRESSURE_REAR)
}

/// The fitted tyre, a period 7.00-14 cross-ply (bias-ply) with an 8 ply rating, at
/// `pressure` [bar]. No force data was found for it; estimates on the city car's
/// cross-ply basis (period bias-ply passenger tyres), moved to this size and load:
/// - reference load 3500 N (the bus's static corner loads are 2.5-3.2 kN unladen, up to
///   5.6 kN at the gross mass);
/// - peak friction 0.80 lateral / 0.85 longitudinal at the reference load, −0.10 per unit
///   of load above it (period cross-plies on dry tarmac, as the city car's);
/// - cornering coefficient 0.13 per degree at the reference load (bias-ply 0.11-0.15,
///   as the city car's), its peak against load at 1.7 times the reference; slip
///   stiffness 12 per unit slip of load; shape factors 1.35 (a gentle fall-off past the
///   peak); camber thrust 1.5 times a radial's;
/// - relaxation lengths 2.75 radii lateral and one radius longitudinal (the city car's
///   cross-ply's ratios: 0.93 m and 0.34 m here);
/// - pneumatic trail 35 mm at the reference load (a longer contact than the saloon's
///   30 mm);
/// - rolling resistance 0.015 (period cross-plies at 2-2.3 bar 0.012-0.018);
/// - radial rate from `k_radial`; only that follows the pressure (the rest are taken at
///   the placard pressures).
pub fn tyre(pressure: f64) -> TyreParams {
    let base = crate::cars::hatchback_4x4::road_tyre(k_radial(pressure));
    let fz0 = 3500.0;
    let ky2 = 1.7;
    let coef: f64 = 0.13;
    let c_alpha = coef.to_degrees() * fz0;
    TyreParams {
        radius: TYRE_RADIUS,
        fz0,
        cx: 1.35,
        mux: 0.85,
        mux_load: -0.10,
        ex: -1.0,
        kx: 12.0,
        cy: 1.35,
        muy: 0.80,
        muy_load: -0.10,
        ey: -1.0,
        ky1: coef.to_degrees() / (2.0 * (1.0f64 / ky2).atan()).sin(),
        ky2,
        camber_thrust: 1.5 * base.camber_thrust,
        trail0: 0.035,
        rolling_resistance: 0.015,
        carcass_ky: c_alpha / (2.75 * TYRE_RADIUS),
        carcass_kx: 12.0 * fz0 / TYRE_RADIUS,
        carcass_dx: 1100.0,
        carcass_dy: 500.0,
        // Contact width about 0.8 of the section (as the other cars' road tyres).
        width: 0.80 * TYRE_WIDTH,
        // On soil: a period road tyre's rib pattern, about 30 % void (passenger and
        // light-truck road tyres 25-35 %; estimate, as the other cars' road tyres).
        tread_soil: 0.30,
        ..base
    }
}

// ---- Front suspension ----------------------------------------------------------------

/// Kingpin inclination and caster [deg] (4°20' and 2°30': an enthusiast site's figures for
/// the earlier bus of the same layout; weak, no figure for these years found).
pub const KINGPIN_INCLINATION_DEG: f64 = 4.0 + 20.0 / 60.0;
pub const CASTER_DEG: f64 = 2.5;
/// The kingpin's distance inboard of the wheel's centre plane at wheel-centre height [m]
/// (estimate: the drum, its backing plate and the carrier's pins between them); with the
/// inclination a scrub radius of about 70 mm (positive, usual for period vans).
pub const KINGPIN_OFFSET: f64 = 0.095;
/// Heights of the two tubes' axes [m] (estimate): the lower tube's underside at the
/// published unladen ground clearance (a tube of 60 mm), the tubes 0.20 m apart.
pub const LOWER_TUBE_Y: f64 = GROUND_CLEARANCE + 0.030;
pub const UPPER_TUBE_Y: f64 = LOWER_TUBE_Y + 0.200;
/// The arms: 0.28 m from the tube's axis to the carrier's pin, level at rest (estimate,
/// no drawing found), the tubes' ends (the arms' pivots) 0.50 m out from the centreline.
pub const ARM_LENGTH: f64 = 0.280;
pub const TUBE_END_Z: f64 = 0.500;

/// A point on the kingpin axis at height `y` [m] (right side).
pub fn kingpin_at(y: f64) -> Vector3<f64> {
    let dy = y - wheel_centre_front();
    Vector3::new(
        WHEELBASE / 2.0 - dy * CASTER_DEG.to_radians().tan(),
        y,
        TRACK_FRONT / 2.0 - KINGPIN_OFFSET - dy * KINGPIN_INCLINATION_DEG.to_radians().tan(),
    )
}

/// The carrier's pins (kingpin ends) and the arms' pivots on the tubes' ends.
pub fn upper_joint() -> Vector3<f64> {
    kingpin_at(UPPER_TUBE_Y)
}
pub fn lower_joint() -> Vector3<f64> {
    kingpin_at(LOWER_TUBE_Y)
}
pub fn upper_pivot() -> Vector3<f64> {
    Vector3::new(upper_joint().x + ARM_LENGTH, UPPER_TUBE_Y, TUBE_END_Z)
}
pub fn lower_pivot() -> Vector3<f64> {
    Vector3::new(lower_joint().x + ARM_LENGTH, LOWER_TUBE_Y, TUBE_END_Z)
}

/// Torsion leaves: two packs of 9 (parts), one in each tube, anchored at the tube's centre
/// by a screw; each half works one arm, 0.50 m from the anchor to the arm (the tube's
/// half length, estimate). No leaf dimensions, front wheel rate, ride frequency or laden
/// ride height of this bus were found (the manual's loaded clearance of 200 mm is the
/// heavier one-ton model's, on other springs), so the front rate is set by a design
/// rule, not measured: the car's weakest figure. The rule (estimate, textbook: the
/// "flat ride" guideline of vehicle dynamics texts after Olley, a rear ride frequency
/// 10 to 20 % above the front's) with the middle of its range, 1.15, on the rear's ride
/// frequency from its bars (`REAR_RIDE_HZ`, from parts figures): `FRONT_RIDE_HZ`. The
/// leaves' thickness is then what gives that rate at an assumed width of 25 mm
/// (`leaf_thickness`, about 4.2 mm: a consequence, printed by the rest test with its
/// stress, not a measurement).
pub const LEAVES: f64 = 9.0;
pub const LEAF_WIDTH: f64 = 0.025;
pub const LEAF_LENGTH: f64 = 0.500;
/// The rear's ride frequency unladen [Hz]: the model's from the rear bars and the swing
/// axle's motion (the rest test checks the model against it within 2 %).
pub const REAR_RIDE_HZ: f64 = 1.71;
/// Rear over front ride frequency (estimate: the middle of the flat-ride guideline's 1.10
/// to 1.20).
pub const FLAT_RIDE_RATIO: f64 = 1.15;
pub const FRONT_RIDE_HZ: f64 = REAR_RIDE_HZ / FLAT_RIDE_RATIO;
/// Sprung mass on a front wheel unladen [kg]: the mean corner load less the corner's
/// unsprung mass.
pub fn front_sprung_corner() -> f64 {
    FRONT_CORNER_LOAD / 9.81 - FRONT_CORNER_MASS
}
/// Front wheel rate [N/m] for `FRONT_RIDE_HZ` on that mass.
pub fn front_wheel_rate() -> f64 {
    (std::f64::consts::TAU * FRONT_RIDE_HZ).powi(2) * front_sprung_corner()
}
/// The leaves' thickness that gives `front_torsion_rate` with 9 leaves of `LEAF_WIDTH` in
/// each of the two packs [m] (derived; bisection on `leaf_pack_rate`).
pub fn leaf_thickness() -> f64 {
    let want = 0.5 * front_torsion_rate();
    let (mut lo, mut hi) = (0.001, 0.010);
    for _ in 0..60 {
        let t = 0.5 * (lo + hi);
        if leaf_pack_rate(LEAVES, LEAF_WIDTH, t, LEAF_LENGTH) < want {
            lo = t;
        } else {
            hi = t;
        }
    }
    0.5 * (lo + hi)
}

/// Torsion rate of a pack of `n` thin rectangular leaves `b` × `t`, length `l`, each
/// twisting on its own (no friction between them) [Nm/rad]: n G β b t³ / l, β = (1 −
/// 0.63 t/b) / 3 (the thin-rectangle torsion constant).
pub fn leaf_pack_rate(n: f64, b: f64, t: f64, l: f64) -> f64 {
    n * G_SPRING_STEEL * (1.0 - 0.63 * t / b) / 3.0 * b * t.powi(3) / l
}

/// Largest shear stress in a leaf [Pa] with the pack twisted by `theta` [rad]: G t θ / l.
pub fn leaf_shear(t: f64, l: f64, theta: f64) -> f64 {
    G_SPRING_STEEL * t * theta / l
}

/// Both packs acting on one wheel (upper and lower arm turn together) [Nm/rad]: the
/// front wheel rate times the arm's length squared (the wheel moves with the arms' ends).
pub fn front_torsion_rate() -> f64 {
    front_wheel_rate() * ARM_LENGTH * ARM_LENGTH
}

/// Front anti-roll bar (manual: fitted, on the lower arms): 15 mm, 1.0 m between its
/// clamps on the two lower arms, its ends turning with the arms (assumed). As force per
/// metre of left/right wheel travel difference [N/m]: its torsion rate over the arm's
/// length squared.
pub const FRONT_BAR: f64 = 0.015;
pub fn front_arb_rate() -> f64 {
    crate::cars::cup_hatchback::bar_rate(FRONT_BAR, 1.0) / ARM_LENGTH.powi(2)
}

/// Steering: the steering arms behind the kingpins, 0.14 m long (estimate), their ends
/// inboard for Ackermann towards the rear axle's centre; the two track rods from a swing
/// lever on the centreline (inner joints 0.12 m apart, estimate) at the arms' height.
pub const STEER_ARM: f64 = 0.140;
pub fn tie_rod_outer() -> Vector3<f64> {
    let k = kingpin_at(0.330);
    Vector3::new(k.x - STEER_ARM, 0.330, k.z - STEER_ARM * k.z / WHEELBASE)
}
pub const SWING_LEVER: Vector3<f64> = Vector3::new(1.060, 0.330, 0.030);
pub const TIE_ROD_INNER_OFFSET: Vector3<f64> = Vector3::new(0.0, 0.0, 0.030);

/// Travel of the track rods' inner ends at full lock [m], each way: set so the outer
/// wheel's lock gives the published 12 m turning circle (kerb to kerb, 2 (wheelbase /
/// sin(outer) + half the tyre width)): an outer lock of about 24 deg (see the steering
/// test).
pub const STEER_TRAVEL: f64 = 0.0600;
/// Turns of the steering wheel lock to lock (manual).
pub const STEER_TURNS: f64 = 2.8;

// ---- Rear suspension -----------------------------------------------------------------

/// Swing axle: the tube's inner joint 0.10 m from the centreline (estimate), at the half
/// shaft's height: the wheel centre plus the hub gears' centre distance (assumed 75 mm,
/// see the module table), the tube level at rest.
pub const SWING_JOINT_Z: f64 = 0.100;
pub const HUB_GEAR_RISE: f64 = 0.075;
/// Spring plate: from the torsion bar's outer end, 0.45 m ahead of the axle (estimate, no
/// figure found), 0.55 m out from the centreline (just inboard of the brake), level with
/// the tube at rest (estimate), to the hub's gear case.
pub const PLATE_LENGTH: f64 = 0.450;
pub const PLATE_Z: f64 = 0.550;
pub fn swing_joint() -> Vector3<f64> {
    Vector3::new(
        -WHEELBASE / 2.0,
        wheel_centre_rear() + HUB_GEAR_RISE,
        SWING_JOINT_Z,
    )
}
pub fn plate_root() -> Vector3<f64> {
    Vector3::new(
        -WHEELBASE / 2.0 + PLATE_LENGTH,
        wheel_centre_rear() + HUB_GEAR_RISE,
        PLATE_Z,
    )
}
pub fn plate_end() -> Vector3<f64> {
    Vector3::new(
        -WHEELBASE / 2.0,
        wheel_centre_rear() + HUB_GEAR_RISE,
        PLATE_Z,
    )
}
/// Rear torsion bars: 590 mm long (parts), 29 mm (parts, one retailer: weak); splined
/// ends of 25 mm each (assumed) leave 0.54 m active.
pub const REAR_BAR: f64 = 0.029;
pub const REAR_BAR_ACTIVE: f64 = 0.590 - 2.0 * 0.025;
pub fn rear_torsion_rate() -> f64 {
    crate::cars::cup_hatchback::bar_rate(REAR_BAR, REAR_BAR_ACTIVE)
}
/// Spur reduction gears in the hubs (manual).
pub const HUB_RATIO: f64 = 1.26;

// ---- Masses ------------------------------------------------------------------------------

const fn item(label: &'static str, kg: f64, at: &'static [(&'static str, f64)]) -> MassItem {
    MassItem { label, kg, at }
}

/// The sprung masses, item by item (estimates from typical component masses of the kind;
/// places from the layout of a forward-control rear-engined bus, estimate). The fuel
/// (40 l, manual) at 0.74 kg/l.
pub const MASS_ITEMS: &[MassItem] = &[
    item("engine (air-cooled flat four) dressed: fan and shroud, carburettor, dynamo, flywheel, clutch, oil", 110.0, &[("EM", 0.70), ("EC", 0.30)]),
    item("transaxle: gearbox, final drive, oil", 38.0, &[("GM", 0.60), ("GF", 0.40)]),
    item("exhaust, heat exchangers, silencer", 14.0, &[("EC", 0.50), ("EM", 0.50)]),
    item("fuel tank (empty), above the gearbox", 8.0, &[("RD", 0.80), ("GM", 0.20)]),
    item("fuel, full 40 l", 29.6, &[("RD", 0.80), ("GM", 0.20)]),
    item("battery, 6 V 77 Ah", 20.0, &[("EM_r", 0.50), ("RD_r", 0.50)]),
    item("spare wheel, jack, tools (behind the cab's bench)", 22.0, &[("B1", 0.50), ("F1", 0.50)]),
    item("cab bench", 20.0, &[("SE", 1.0)]),
    item("middle bench", 18.0, &[("C0", 0.40), ("F2", 0.30), ("C1", 0.30)]),
    item("rear bench", 20.0, &[("D0", 0.40), ("F3", 0.30), ("D1", 0.30)]),
    item("glass: split windscreen, side windows, rear window", 35.0, &[("A1", 0.15), ("A2", 0.10), ("B2", 0.15), ("C2", 0.15), ("D2", 0.15), ("C1", 0.10), ("D1", 0.10), ("E2", 0.10)]),
    item("doors: two cab doors, the side doors", 55.0, &[("A1", 0.30), ("A0", 0.20), ("B1", 0.30), ("C1", 0.20)]),
    item("engine lid, rear hatch", 18.0, &[("RT", 0.50), ("E1", 0.30), ("E2", 0.20)]),
    item("bumpers and their mounts", 20.0, &[("FB", 0.50), ("RB", 0.50)]),
    item("dashboard, instruments, heater ducts", 12.0, &[("FW", 1.0)]),
    item("steering box, column, drag link, swing lever", 14.0, &[("RK", 0.50), ("FW", 0.50)]),
    item("front axle beam: tubes, torsion leaves, side plates, anti-roll bar", 38.0, &[("UT", 0.50), ("LT", 0.50)]),
    item("rear torsion bar housing, bars", 16.0, &[("TH", 1.0)]),
    item("headlining, floor covering, trims", 25.0, &[("F1", 0.20), ("F2", 0.20), ("F3", 0.20), ("B2", 0.20), ("D2", 0.20)]),
    item("loom, lamps, horn", 10.0, &[("FW", 0.40), ("RT", 0.30), ("F2", 0.30)]),
    item("pedals, master cylinder, brake pipes", 6.0, &[("CF", 1.0)]),
    item("driver (on the left of the cab's bench)", DRIVER, &[("SE_l", 1.0)]),
];

/// Body in white (the welded shell with its floor rails and crossmembers, sealer and
/// paint; not the doors, lids or glass) [kg]: assumed (no figure found). The beam
/// model's steel is part of it; the rest is spread over the shell's nodes.
pub const BODY_IN_WHITE: f64 = 330.0;

/// Unsprung masses [kg] (estimate): a front corner (14 in steel wheel 8.5, 7.00-14 tyre 10,
/// 250 mm drum 7, hub, stub axle and kingpin carrier 6, shoes and backing plate 2.5, the
/// arms' rear halves 1.5, half the damper 0.5); a rear half-axle (wheel and tyre 18.5,
/// drum 7, gear case with its gears and oil 12, tube and half shaft 9, shoes and backing
/// plate 2, half the spring plate 1, half the damper 0.5).
pub const FRONT_CORNER_MASS: f64 = 36.0;
pub const REAR_HALF_AXLE_MASS: f64 = 50.0;

/// The mass not found by the itemisation: the published unladen mass (with the driver)
/// less the items, the body in white and the unsprung masses [kg] (spread like the shell).
pub fn remainder() -> f64 {
    let items: f64 = MASS_ITEMS.iter().map(|it| it.kg).sum();
    UNLADEN_WITH_DRIVER
        - items
        - BODY_IN_WHITE
        - 2.0 * FRONT_CORNER_MASS
        - 2.0 * REAR_HALF_AXLE_MASS
}

// ---- The car -----------------------------------------------------------------------------

/// The bus with its driver, unladen, on its fitted tyres at the placard pressures.
pub fn params() -> CarParams {
    let v = Vector3::new;
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    let (wcf, wcr) = (wheel_centre_front(), wheel_centre_rear());
    CarParams {
        max_step: 0.001,
        n_flex: 6,
        flex_cap_hz: 150.0,
        modal_damping: 0.03,
        gravity: 9.81,
        body: body(),
        frame_params: frame_params(),
        wheelbase: WHEELBASE,
        track_front: TRACK_FRONT,
        track_rear: TRACK_REAR,
        front: Axle {
            suspension: Suspension::TwinTrailingArm(TwinTrailingArm {
                wheel_centre: v(xf, wcf, TRACK_FRONT / 2.0),
                upper_joint: upper_joint(),
                lower_joint: lower_joint(),
                tie_rod_outer: tie_rod_outer(),
                upper_pivot_node: "UT".into(),
                lower_pivot_node: "LT".into(),
                axis_span: 0.450,
                rack_node: "RK".into(),
                tie_rod_inner_offset: TIE_ROD_INNER_OFFSET,
                torsion_rate: front_torsion_rate(),
                // Damper from the carrier (at the lower arm's end) up to a bracket on the
                // beam's side plate (estimate).
                damper_body: v(xf + 0.020, LOWER_TUBE_Y + 0.015, 0.600),
                damper_node: "DF".into(),
                mass: FRONT_CORNER_MASS,
                cg: v(xf, wcf, 0.640),
                // Wheel, tyre and drum (about 26 kg about the wheel centre, 0.05 m out
                // from the corner's mass centre) and the carrier (estimate).
                inertia: v(0.65, 0.65, 0.30),
            }),
            // Camber 0°40' (the enthusiast site's figure for the earlier bus; weak); toe
            // 0 unladen (manual).
            static_camber_deg: 40.0 / 60.0,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::SwingAxle(SwingAxle {
                wheel_centre: v(xr, wcr, TRACK_REAR / 2.0),
                inner_node: "SI".into(),
                plate_node: "TH".into(),
                plate_end: plate_end(),
                torsion_rate: rear_torsion_rate(),
                // Damper from the gear case behind the axle up to the body (estimate).
                damper_body: v(xr - 0.060, wcr, 0.560),
                damper_node: "RD".into(),
                hub_ratio: Some(HUB_RATIO),
                mass: REAR_HALF_AXLE_MASS,
                // Wheel, drum and gear case outboard, the tube inboard (estimate).
                cg: v(xr, wcr + 0.020, 0.520),
                inertia: v(1.6, 1.6, 0.6),
            }),
            // No figure found: the wheels upright at rest (assumed).
            static_camber_deg: 0.0,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        // Front: the leaves are the spring (their rate is in the axle); this is the damper
        // (assumed: 650 bump / 1400 rebound N s/m at about the wheel's travel, about 0.25
        // / 0.55 of critical) and its stops.
        front_coilover: CoilOver {
            rate: 0.0,
            bump_damping: 650.0,
            rebound_damping: 1_400.0,
            bump_gap: 0.070,
            bump_rate: 100_000.0,
            droop_gap: 0.080,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // Rear: the bars are the spring; the dampers (assumed: 1200 bump / 2700 rebound
        // N s/m, about 0.2 / 0.45 of critical) with the axle's stops.
        rear_coilover: CoilOver {
            rate: 0.0,
            bump_damping: 1_200.0,
            rebound_damping: 2_700.0,
            bump_gap: 0.080,
            bump_rate: 150_000.0,
            droop_gap: 0.100,
            droop_rate: 400_000.0,
            perch_offset: 0.0,
        },
        front_arb: front_arb_rate(),
        rear_arb: 0.0,
        tyre_front: tyre(PRESSURE_FRONT),
        tyre_rear: tyre(PRESSURE_REAR),
        // 7.00-14: section height about 160 mm, the carcass bottoms at about 85 % of it.
        rim: Rim {
            bottoming: 0.85 * 0.90 * TYRE_WIDTH,
            k: 1.0e6,
            c: 3.0e3,
            mu: 0.5,
            max: 50.0e3,
        },
        engine: engine(),
        drive: DriveLayout {
            // Longitudinal engine behind the axle, its pulley end facing rearwards,
            // turning clockwise seen from that end (assumed, as the city car's): the
            // crank's rotation vector points forwards.
            crank_axis: Vector3::x(),
            engine_mounts: ["EM_r", "EM_l", "EC", "GM_r", "GM_l", "GF_r", "GF_l"]
                .map(String::from)
                .to_vec(),
            driven_axle: 1,
            // Final drive in the transaxle casing bolted to the body; the hub gears'
            // reaction is on the half-axles (`SwingAxle::hub_ratio`).
            drive: FinalDrive {
                diff: DiffKind::Open,
                mount: DiffMount::Body(["GM_r", "GM_l", "GF_r", "GF_l"].map(String::from).to_vec()),
            },
            transfer: None,
        },
        driveline: driveline(),
        brakes: brakes(),
        aero: Aero {
            rho: 1.225,
            cda: DRAG_COEFFICIENT * frontal_area(),
            // No lift data: small lift on both axles (assumed).
            cla_front: 0.10,
            cla_rear: 0.10,
            centre_of_pressure: v(0.30, 1.00, 0.0),
        },
        // Steering box, drop arm, drag link and swing lever to the track rods; in the
        // model their kinematic equivalent over the small travel of the track rods'
        // inner ends, a rack. Arms behind the axle: the inner ends move left for a right
        // turn (negative).
        steering: Steering {
            rack_travel: STEER_TRAVEL,
            rack_per_rad: -2.0 * STEER_TRAVEL / (STEER_TURNS * std::f64::consts::TAU),
            tau: 0.03,
        },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Drag coefficient (reference: a wind-tunnel test of a 1:10 model of the production
/// shape, 1949; another edition says 0.45).
pub const DRAG_COEFFICIENT: f64 = 0.44;
/// Frontal area [m²] (estimate from the front view's sections, no drawing measured): the
/// body 1.72 m wide (the panels inside the 1.75 m over the bumpers) from 0.30 m to the
/// 1.925 m roof, less its four rounded corners (0.15 m radius); the tyres below the body
/// (2 × 0.18 × 0.30 m) and the front beam and underbody between them (1.0 × 0.10 m).
pub fn frontal_area() -> f64 {
    let r: f64 = 0.15;
    1.72 * (HEIGHT - 0.30) - 4.0 * (4.0 - std::f64::consts::PI) / 4.0 * r * r
        + 2.0 * 0.18 * 0.30
        + 1.0 * 0.10
}

// ---- Engine and driveline ----------------------------------------------------------------

/// Firing angles of a flat four, evenly every 180 deg (order 1-4-3-2, manual).
pub const FIRING_FLAT4: [f64; 4] = [0.0, 180.0, 360.0, 540.0];

/// The 1.5 litre flat four: 32.4 kW (44 PS DIN) at 4000 rpm (manual) and 102 Nm at 2000
/// rpm (reference); the rest an estimate in the shape of period curves of small two-valve
/// pushrod engines with one carburettor: broad below the torque peak; past the power
/// peak power falls to about 93 % at 1.125 and 80 % at 1.25 times its speed (the same fall
/// as the city car's and the saloon's tables, the repository's estimate for such
/// engines). Derived from that shape alone, not from the top speed.
pub fn engine() -> EngineParams {
    EngineParams {
        id: "1.5",
        name: "1.5 flat four / 44 PS",
        wot: vec![
            (0.0, 60.0),     // extrapolated (below idle)
            (500.0, 72.0),   // extrapolated (below idle)
            (1000.0, 88.0),  // estimate
            (1500.0, 97.0),  // estimate
            (2000.0, 102.0), // published peak torque
            (2500.0, 100.5), // estimate
            (3000.0, 96.5),  // estimate
            (3500.0, 86.5), // estimate (98 % of peak power: the curve no steeper here than the peak's own power line, so the peak stays at 4000 rpm)
            (4000.0, 77.4), // published peak power (32.4 kW)
            (4500.0, 63.9), // extrapolated: 93 % of peak power
            (5000.0, 49.5), // extrapolated: 80 %
            (5500.0, 32.1), // extrapolated: 57 %
        ],
        // The roadster's closed-throttle friction and pumping scaled by displacement (the
        // same motoring mean effective pressure, as the other cars). The cooling fan's
        // power is inside the DIN rating, so it is not added here.
        friction: [8.96, 0.0187, 1.49e-5],
        // Crank, flywheel (about 8 kg, 280 mm) and clutch (estimate).
        inertia: 0.10,
        idle_rpm: 850.0,
        idle_base: 0.12,
        idle_gain: 0.6,
        idle_max: 0.40,
        // No limiter and no factory maximum found: the valve train's limit taken as from
        // 4600 rpm (assumed), the fuel cut over a band standing in for the engine running
        // out of breath there.
        limiter_rpm: 4600.0,
        limiter_band: 400.0,
        manifold_tau: 0.05,
        throttle_flow_k: 0.5,
        cylinders: 4,
        firing_deg: &FIRING_FLAT4,
    }
}

/// Efficiency of the drive from the clutch to the wheels at full load, stage by stage
/// (estimate: the usual ranges for a gear stage with its shafts' rolling bearings in
/// transmission textbooks, recalled, not re-read here; a bare spur mesh alone is 0.99 or
/// better; the middle of each range). Seals and the oil's churning are not in these
/// figures: the churning is `spin_loss` (speed-dependent), the seals are left out. The
/// city car, with a transaxle of the same kind, has a whole-driveline textbook figure of
/// 0.87 instead (its own basis): the two methods differ by about 8 %, and which is nearer
/// is not settled.
/// - the gearbox: a two-shaft box, the input shaft's gears meshing with the pinion
///   shaft's, so every forward gear is one spur (helical) mesh and none is direct
///   (the layout of the transaxles of the kind; general knowledge, not checked in a
///   document): 0.985 (0.98-0.99);
/// - the final drive, a spiral-bevel crown wheel and pinion: 0.965 (0.95-0.98);
/// - the hubs' spur reduction gears: 0.985 (0.98-0.99).
///
/// The product, 0.936; the oil's churning is `spin_loss`, apart.
pub const DRIVELINE_EFFICIENCY: f64 = 0.985 * 0.965 * 0.985;

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        // Manual: 3.80, 2.06, 1.22, 0.82, reverse 3.88; final drive 4.375 and the hubs'
        // 1.26 (the overall ratio from the gearbox to the wheels).
        ratios: vec![3.80, 2.06, 1.22, 0.82],
        reverse: 3.88,
        final_drive: 4.375 * HUB_RATIO,
        // Mesh by mesh (`DRIVELINE_EFFICIENCY`): every gear one mesh, the same in all.
        efficiency_indirect: DRIVELINE_EFFICIENCY,
        efficiency_direct: DRIVELINE_EFFICIENCY,
        direct_gear: None,
        spin_loss: 0.03,
        // About twice the engine's peak torque (assumed).
        clutch_capacity: 200.0,
        auto_clutch: true,
        launch_bite_rpm: 1000.0,
        launch_full_rpm: 2200.0,
        drive_lo_rpm: 800.0,
        drive_hi_rpm: 1200.0,
        sync_rpm: 100.0,
        takeup_slip_rpm: 1000.0,
        lsd_preload: 0.0,
        lsd_ramp: 0.0,
        lsd_ramp_coast: 0.0,
        lsd_viscous: 0.0,
        lsd_viscous_max: 0.0,
        constraint_tau: 0.004,
        // H-pattern change by hand, a long lever.
        upshift_cut: 0.30,
        downshift_neutral: 0.20,
        engage_time: 0.30,
        auto_blip: true,
        upshift_sync_cut: 0.5,
        // 14 in steel wheel (about 0.13 kg m²), 7.00-14 tyre (about 0.85), 250 mm drum
        // and hub (0.08); the rear with the half shaft and the gears referred through the
        // hub ratio (about 0.03) (estimate).
        wheel_inertia_front: 1.06,
        wheel_inertia_rear: 1.09,
        crash_box: None,
    }
}

/// Brake hardware: 250 mm drums front and rear, shoes 55 mm front and 45 mm rear, two
/// 25.4 mm front wheel cylinders per wheel (parts); the rest assumed and flagged.
pub mod brake_hw {
    /// Pedal force at full pedal [N]: a hard stop, unassisted (assumed, as the city car's).
    pub const PEDAL_FORCE: f64 = 500.0;
    /// Pedal lever ratio (assumed: unassisted drums on a heavy vehicle, a long pedal).
    pub const PEDAL_RATIO: f64 = 5.0;
    /// Master cylinder bore [m]: 7/8 in (assumed).
    pub const MASTER_BORE: f64 = 0.02222;
    /// Wheel cylinder bores [m]: 25.4 mm front (parts), 7/8 in rear (assumed).
    pub const FRONT_CYLINDER: f64 = 0.0254;
    pub const REAR_CYLINDER: f64 = 0.02222;
    /// Drum radius [m] (250 mm, parts; the rear assumed the same), shoe widths [m] (parts).
    pub const DRUM_RADIUS: f64 = 0.125;
    pub const FRONT_SHOE_WIDTH: f64 = 0.055;
    pub const REAR_SHOE_WIDTH: f64 = 0.045;
    /// Brake factors (drum torque over one shoe's actuating force times the drum radius)
    /// at lining mu 0.38 (assumed, textbook values): two leading shoes in front, each with
    /// its own cylinder, about 2 × 1.4 = 2.8; a leading and a trailing shoe at the rear,
    /// about 2.0 (as the other cars).
    pub const FRONT_FACTOR: f64 = 2.8;
    pub const REAR_FACTOR: f64 = 2.0;
    /// Lining arc per shoe [deg] (assumed, the usual 100-120).
    pub const LINING_ARC_DEG: f64 = 110.0;

    fn area(d: f64) -> f64 {
        std::f64::consts::PI / 4.0 * d * d
    }
    /// Line pressure at full pedal [Pa].
    pub fn line_pressure() -> f64 {
        PEDAL_FORCE * PEDAL_RATIO / area(MASTER_BORE)
    }
    /// Brake torque per wheel at full pedal [Nm]: factor × p A × drum radius.
    pub fn front_torque() -> f64 {
        FRONT_FACTOR * line_pressure() * area(FRONT_CYLINDER) * DRUM_RADIUS
    }
    pub fn rear_torque() -> f64 {
        REAR_FACTOR * line_pressure() * area(REAR_CYLINDER) * DRUM_RADIUS
    }
    /// Mean lining pressure at a drum torque [Pa] (two shoes, μ 0.38): a check that the
    /// torques are within what a lining carries (about 1-2 MPa in a hard stop).
    pub fn lining_pressure(torque: f64, width: f64) -> f64 {
        torque / (0.38 * width * DRUM_RADIUS * DRUM_RADIUS * LINING_ARC_DEG.to_radians() * 2.0)
    }
}

pub fn brakes() -> BrakeParams {
    // Unassisted, no pressure limiting valve found: one line pressure front and rear.
    // Handbrake on the rear drums by lever and cables (manual: kind), through the shared
    // estimated linkage (`driveline::handbrake_hw`) with the rear drums' radius and shoe
    // factor: about 956 Nm per wheel. The rear drum is on the wheel's side of the hub
    // gears (the wheel's bolts go through the drum to the hub on the gears' output
    // shaft: the layout of such hubs, general knowledge, not checked in a document), so
    // it turns with the wheel and its torque is the wheel's: no hub ratio between them.
    BrakeParams {
        front_max: brake_hw::front_torque(),
        rear_max: brake_hw::rear_torque(),
        handbrake_max: crate::driveline::handbrake_hw::drum_torque(
            brake_hw::REAR_FACTOR,
            brake_hw::DRUM_RADIUS,
        ),
        handbrake_axle: 1,
    }
}

// ---- Body ----------------------------------------------------------------------------

/// Sections of the equivalent beam frame, as the other unibody cars' (main: the floor's
/// rails and crossmembers, the sills and the front beam's side plates; secondary: pillars,
/// roof bows and window frames; panels: floor, roof, the sides below the windows, front
/// and rear panels as steel shear panels). Sized to the assumed torsional stiffness of
/// about 6000 Nm/deg between the front beam's lower tube ends and the rear torsion bar
/// housing's ends and the swing axles' joints (see the module header).
pub fn frame_params() -> FrameParams {
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.055,
        main_wall: 0.0011,
        secondary_size: 0.033,
        secondary_wall: 0.0007,
        panel_thickness: 0.00017,
    }
}

pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["LT".into(), "TH".into()],
        contact: BodyContact {
            // Underbody: the front panel's foot, the front beam's lower tube (its
            // underside 30 mm below its axis: the lowest point, at the published 225 mm),
            // the floor's rails and sills, the rear torsion bar housing, the transaxle
            // (its underside 60 mm below the swing joints), the engine (its sump 0.20 m
            // below its mounts), the rear panel's foot; upper body: the front panel at
            // the waist, the roof's corners and middle, the waist at the rear.
            points: [
                ("FB", 0.0),
                ("LT", -0.030),
                ("L1", 0.0),
                ("B0", 0.0),
                ("C0", 0.0),
                ("D0", 0.0),
                ("TH", 0.0),
                ("SI", -0.060),
                ("EM", -0.200),
                ("RB", 0.0),
                ("FW", 0.0),
                ("A2", 0.0),
                ("C2", 0.0),
                ("E2", 0.0),
                ("E1", 0.0),
                ("A1", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
            .to_vec(),
            // Outer skin where it stands out past the frame (measured from our mesh,
            // `vehicles::build_driven_bus` on the physics' wheel centres at rest, the
            // mirrors left out: over 3000 directions the skin vertex furthest past these
            // points and the tyres, taken in turn): the roof's front edge over the
            // windscreen (18.2 cm past before), the front bumper's end (12.6), the rear
            // bumper's end at the corner (11.8), the valance under the tail (11.3), the
            // roof's front corner (10.0), the rear panel at the engine lid (8.5); then the
            // roof's crown, flat at 1.926 m from x -1.64 to +1.66 m and 4.6 cm over the
            // roof's edge points, by its two ends. Furthest left: 3.9 cm (the roof's
            // front corner, low). The roof's front edge and the crown's two ends are on
            // the centreline (`A2` and `E2` are at z = 0.800), so each pair's two points
            // share one place: twice the stiffness and twice the load limit of any other
            // point there, as the saloon's bonnet edge.
            skin: [
                ("A2", [0.250, -0.049, -0.800]),
                ("FB", [-0.112, -0.014, 0.148]),
                ("E0", [0.002, -0.014, 0.008]),
                ("RB", [-0.014, -0.131, -0.317]),
                ("A2", [0.188, -0.043, -0.139]),
                ("RT", [-0.035, -0.194, -0.180]),
                ("A2", [-0.080, 0.046, -0.800]),
                ("E2", [0.230, 0.046, -0.800]),
            ]
            .map(|(n, o)| (n.to_string(), o))
            .to_vec(),
            k: 3.0e5,
            c: 3.0e3,
            mu: 0.5,
            v0: 0.05,
            max: 20.0e3,
        },
    }
}

/// Steel mass of the beam model's members and panels [kg] (as `FrameModel` sums it).
pub fn structure_mass(def: &FrameDef, p: &FrameParams) -> f64 {
    crate::cars::cup_hatchback::structure_mass(def, p)
}

/// The body as a coarse equivalent beam frame with its lumped masses.
pub fn frame() -> FrameDef {
    let mut f = structure();
    let shell = BODY_IN_WHITE - structure_mass(&f, &frame_params());
    let rest = remainder();
    for it in MASS_ITEMS {
        for &(node, share) in it.at {
            if node.ends_with("_l") || node.ends_with("_r") {
                f.mass_at(node, it.kg * share, it.label);
            } else {
                f.mass_sym(node, it.kg * share, it.label);
            }
        }
    }
    for (node, share) in [
        ("FB", 0.05),
        ("FW", 0.05),
        ("A0", 0.04),
        ("A1", 0.04),
        ("A2", 0.04),
        ("B0", 0.06),
        ("B1", 0.04),
        ("B2", 0.04),
        ("C0", 0.06),
        ("C1", 0.04),
        ("C2", 0.04),
        ("D0", 0.06),
        ("D1", 0.04),
        ("D2", 0.04),
        ("E0", 0.05),
        ("E1", 0.04),
        ("E2", 0.04),
        ("L1", 0.04),
        ("L2", 0.04),
        ("L3", 0.04),
        ("WF", 0.02),
        ("WR", 0.02),
        ("RB", 0.03),
        ("RT", 0.03),
    ] {
        f.mass_sym(node, shell * share, "body shell (non-structural share)");
        f.mass_sym(
            node,
            rest * share,
            "remainder to the published unladen mass",
        );
    }
    f
}

/// The frame's nodes, members and panels (no masses).
fn structure() -> FrameDef {
    use TubeKind::{Main as M, Secondary as S};
    let mut f = FrameDef::default();
    f.torsion_nodes = Some(("LT".into(), ["TH".into(), "SI".into()]));
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    let p = |f: &mut FrameDef, name: &str, q: Vector3<f64>| f.node(name, q.x, q.y, q.z);
    let xfront = xf + OVERHANG_FRONT;
    let xrear = xr - OVERHANG_REAR;
    // Side stations (window posts): the windscreen pillar, the cab door's rear post, two
    // posts between the side windows, the rear corner.
    let (xa, xb, xc, xd, xe) = (1.870, 0.780, -0.100, -0.880, -1.950);
    let (ysill, ywaist, yroof) = (0.300, 1.150, 1.880);
    let (zside, zwaist, zroof) = (0.840, 0.860, 0.800);
    // ---- Nodes (right side; mirrored; z = 0 a centre node) -------------------------
    // Front panel.
    f.node("FB", xfront - 0.020, 0.400, 0.700); // front panel foot, bumper mount
    f.node("FX", xfront - 0.020, 0.400, 0.0);
    f.node("FW", xfront - 0.050, ywaist, zwaist - 0.060); // front panel at the waist
    f.node("FY", xfront - 0.050, ywaist, 0.0);
    // Front beam: the tubes' ends (the arms' pivots), the damper brackets, the swing
    // lever.
    p(&mut f, "UT", upper_pivot());
    p(&mut f, "LT", lower_pivot());
    f.node("DF", xf + 0.120, 0.620, 0.550); // front damper top
    p(&mut f, "RK", SWING_LEVER); // steering swing lever (track rods' inner ends)
                                  // Floor: the two rails, the cab floor over the beam, the floor's centre line.
    f.node("L0", xf + 0.280, 0.360, 0.420); // rail front, the beam bolted to it
    f.node("CF", xf + 0.100, 0.620, 0.420); // cab floor on the rails' risers
    f.node("SE", 1.000, 1.050, 0.400); // cab bench (the driver sits here)
    f.node("L1", xb, ysill + 0.020, 0.420);
    f.node("L2", xc, ysill + 0.020, 0.420);
    f.node("L3", PLATE_LENGTH + xr, 0.360, 0.420); // rail at the torsion bar housing
    f.node("F1", xb, ysill + 0.020, 0.0);
    f.node("F2", xc, ysill + 0.020, 0.0);
    f.node("F3", PLATE_LENGTH + xr, 0.360, 0.0);
    // Rear: the torsion bar housing's ends (the spring plates' roots), the swing axles'
    // joints on the transaxle and its mounts, the engine, the dampers' tops.
    p(&mut f, "TH", plate_root());
    p(&mut f, "SI", swing_joint());
    f.node("GF", xr + 0.350, 0.400, 0.120); // transaxle nose mount
    f.node("GM", xr, 0.440, 0.280); // transaxle mounts on the rails' fork
    f.node("EM", xr - 0.350, 0.450, 0.300); // engine at the bell housing
    f.node("EC", xrear + 0.130, 0.550, 0.0); // engine carrier, rear
    f.node("RD", xr - 0.100, 0.750, 0.500); // rear damper top
    f.node("L4", xr - 0.350, 0.420, 0.420); // rail end behind the axle
    f.node("RB", xrear + 0.020, 0.400, 0.700); // rear panel foot, bumper mount
    f.node("RX", xrear + 0.020, 0.400, 0.0);
    f.node("RT", xrear + 0.030, ywaist, zwaist - 0.060); // rear panel at the waist
    f.node("RY", xrear + 0.030, ywaist, 0.0);
    // Sides: at each post the sill (or the arch's end), the waist and the roof's edge.
    f.node("A0", xa, 0.400, zside);
    f.node("A1", xa, ywaist, zwaist);
    f.node("A2", xa - 0.130, yroof, zroof);
    f.node("B0", xb, ysill, zside);
    f.node("B1", xb, ywaist, zwaist);
    f.node("B2", xb, yroof, zroof);
    f.node("C0", xc, ysill, zside);
    f.node("C1", xc, ywaist, zwaist);
    f.node("C2", xc, yroof, zroof);
    f.node("D0", xd, ysill, zside);
    f.node("D1", xd, ywaist, zwaist);
    f.node("D2", xd, yroof, zroof);
    f.node("E0", xe, 0.400, zside);
    f.node("E1", xe, ywaist, zwaist);
    f.node("E2", xe + 0.080, yroof, zroof);
    f.node("WF", xf, 0.760, zside); // front arch top
    f.node("WR", xr, 0.760, zside); // rear arch top
                                    // Roof's centre line.
    f.node("R0", xa - 0.130, HEIGHT, 0.0);
    f.node("R1", xb, HEIGHT, 0.0);
    f.node("R2", xc, HEIGHT, 0.0);
    f.node("R3", xd, HEIGHT, 0.0);
    f.node("R4", xe + 0.080, HEIGHT, 0.0);

    // ---- Members ---------------------------------------------------------------------
    // Floor: the rails from the beam to the engine, crossmembers.
    f.tube("L0", "L1", M);
    f.tube("L1", "L2", M);
    f.tube("L2", "L3", M);
    f.tube("L3", "L4", M);
    f.cross("L0", "L0", M);
    f.tube("L1", "F1", M);
    f.tube("L2", "F2", M);
    f.tube("L3", "F3", M);
    f.tube("F1", "F2", S);
    f.tube("F2", "F3", S);
    // Front beam: its tubes across, the side plates bolting them to the rails, the
    // damper brackets, the swing lever's mount.
    f.cross("UT", "UT", M);
    f.cross("LT", "LT", M);
    f.tube("UT", "LT", M);
    f.tube("LT", "L0", M);
    f.tube("UT", "L0", M);
    f.tube("UT", "DF", S);
    f.tube("DF", "CF", S);
    f.tube("DF", "WF", S);
    f.tube("RK", "L0", S);
    f.tube("RK", "LT", S);
    f.cross("RK", "RK", S);
    // Cab: the floor on its risers, the bench, the front panel, the windscreen pillars.
    f.tube("L0", "CF", M);
    f.tube("CF", "L1", M);
    f.cross("CF", "CF", S);
    f.tube("CF", "SE", S);
    f.tube("SE", "B1", S);
    f.tube("SE", "L1", S);
    f.tube("CF", "WF", S);
    f.tube("FB", "L0", M);
    f.tube("FB", "LT", S);
    f.tube("FB", "A0", M);
    f.tube("FB", "FX", M);
    f.tube("FB", "FW", S);
    f.tube("FX", "FY", S);
    f.tube("FW", "FY", S);
    f.tube("FW", "A1", M);
    f.tube("A0", "A1", S);
    f.tube("A1", "A2", S); // windscreen pillar
    f.tube("A0", "WF", M);
    f.tube("WF", "B0", M);
    f.tube("WF", "A1", S);
    f.tube("A0", "L0", S);
    // Sides: sills, waist rails, roof rails, posts.
    f.tube("B0", "C0", M);
    f.tube("C0", "D0", M);
    f.tube("D0", "WR", M);
    f.tube("WR", "E0", M);
    f.tube("A1", "B1", S);
    f.tube("B1", "C1", S);
    f.tube("C1", "D1", S);
    f.tube("D1", "E1", S);
    f.tube("A2", "B2", S);
    f.tube("B2", "C2", S);
    f.tube("C2", "D2", S);
    f.tube("D2", "E2", S);
    for (lo, mid, hi) in [
        ("B0", "B1", "B2"),
        ("C0", "C1", "C2"),
        ("D0", "D1", "D2"),
        ("E0", "E1", "E2"),
    ] {
        f.tube(lo, mid, S);
        f.tube(mid, hi, S);
    }
    f.tube("WR", "D1", S);
    f.tube("WR", "E1", S);
    // Floor to sills.
    f.tube("L1", "B0", M);
    f.tube("L2", "C0", M);
    f.tube("L3", "D0", M);
    f.tube("L4", "E0", S);
    // Roof bows and the roof's centre line.
    for (side, centre) in [
        ("A2", "R0"),
        ("B2", "R1"),
        ("C2", "R2"),
        ("D2", "R3"),
        ("E2", "R4"),
    ] {
        f.tube(side, centre, S);
    }
    f.tube("R0", "R1", S);
    f.tube("R1", "R2", S);
    f.tube("R2", "R3", S);
    f.tube("R3", "R4", S);
    // Rear: the torsion bar housing across, the transaxle's mounts, the engine's, the
    // rails' fork, the rear panel.
    f.cross("TH", "TH", M);
    f.tube("TH", "L3", M);
    f.tube("TH", "D0", S);
    f.tube("TH", "WR", S);
    f.tube("L3", "GF", S);
    f.tube("GF", "SI", M);
    f.tube("GM", "SI", M);
    f.tube("GF", "GM", S);
    f.cross("GF", "GF", S);
    f.cross("SI", "SI", M);
    f.tube("GM", "L4", M);
    f.tube("GM", "L3", S);
    f.tube("L4", "EM", M);
    f.tube("EM", "GM", M);
    f.tube("EM", "EC", M);
    f.tube("EC", "RX", S);
    f.tube("RD", "WR", S);
    f.tube("RD", "L4", S);
    f.tube("RD", "E1", S);
    f.tube("RD", "D1", S);
    f.cross("RD", "RD", S);
    f.tube("E0", "RB", M);
    f.tube("L4", "RB", M);
    f.tube("RB", "RX", M);
    f.tube("RB", "RT", S);
    f.tube("RT", "RY", S);
    f.tube("RX", "RY", S);
    f.tube("RT", "E1", M);
    f.tube("RT", "E2", S);

    // ---- Steel panels (shear) ----------------------------------------------------------
    f.panel(["L1", "L2", "F2", "F1"]); // floor, middle
    f.panel(["L2", "L3", "F3", "F2"]); // floor, rear
    f.panel(["B0", "C0", "L2", "L1"]); // floor, outer middle
    f.panel(["C0", "D0", "L3", "L2"]); // floor, outer rear
    f.panel(["B0", "C0", "C1", "B1"]); // side below the windows (the side doors' opening is left out)
    f.panel(["C0", "D0", "D1", "C1"]);
    f.panel(["D0", "E0", "E1", "D1"]); // rear quarter over the arch
    f.panel(["A2", "B2", "R1", "R0"]); // roof
    f.panel(["B2", "C2", "R2", "R1"]);
    f.panel(["C2", "D2", "R3", "R2"]);
    f.panel(["D2", "E2", "R4", "R3"]);
    f.panel(["FB", "FW", "FY", "FX"]); // front panel
    f.panel(["RB", "RT", "RY", "RX"]); // rear panel
    f.panel(["E0", "RB", "RT", "E1"]); // rear corner
    f.panel(["FB", "A0", "A1", "FW"]); // front corner
    f
}
