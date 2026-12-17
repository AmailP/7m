//! The saloon: a mid-size three-box family saloon of the mid 1970s, an original design
//! inspired by the four-door saloons of its period. Steel unibody; a 2.3 litre 60-degree
//! pushrod V6 in front, four-speed manual gearbox, a two-piece propeller shaft (sprung)
//! to a live rear axle with an open differential in it (unsprung). Front: double
//! wishbones, the lower one a single transverse arm located fore and aft by a tie bar,
//! coil springs on the lower arms with dampers inside them, an anti-roll bar on drop
//! links to the lower arms. Rear: the live axle on four links (two lower trailing arms,
//! two upper arms angled inward to the differential housing, no Panhard rod), coil
//! springs on the lower arms, separate dampers. Front discs, rear drums, vacuum servo;
//! unassisted rack and pinion.
//!
//! # Measurements and where they come from
//!
//! Source kinds: **database** = a published specification database (period factory
//! figures as listed there); **brochure** = a period factory brochure's technical data
//! (read as quoted by a search index, not seen whole); **reference** = a general
//! reference work's technical table; **parts** = a parts catalogue (listings of the
//! parts fitted; aftermarket); **forum** = an owners' forum post (weak); **derived** =
//! computed here (formula at the value); **estimate** = from geometry, component masses
//! or physics (basis at the value); **assumed** = no source found, a typical value for
//! the kind of part, flagged.
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, width, height | 4340, 1700, 1362 mm | database (the game's body: 4.27 m long, 1.36 m high; the physics uses the published figures) |
//! | wheelbase | 2579 mm | database, reference |
//! | track front / rear | 1422 / 1422 mm | reference |
//! | kerb mass | 1130 kg (the four-door 2.3 in both trims; 1110 kg is the two-door's) | database |
//! | kerb definition | the period one: ready to drive with a full 54 l tank, no driver (not the later definition with a 75 kg driver and 90 % fuel); the 75 kg driver is added once, as a mass item | assumed (the definition is not stated with the figure) |
//! | weight distribution, CG height | from the component masses below | estimate |
//! | engine | 2294 cc 60-degree pushrod V6, bore × stroke 90.0 × 60.14 mm; 79 kW (108 PS) at 5000 rpm, 177 Nm at 3000 rpm | database, reference |
//! | torque curve | the two published points; the rest the shape of period curves of a two-valve pushrod V6 | estimate |
//! | rev limit | none fitted; the valve train's limit taken as 6000 rpm, a plain assumption (no period red line found) | assumed |
//! | gearbox | four speeds, 3.65, 1.97, 1.37, 1.00, reverse 3.66 | brochure (quoted for the 2.0 V6; the 2.3's entry says "as the 2.0" with exceptions not covering the box), forum (same ratios); weak: not confirmed for the 2.3 |
//! | final drive | 3.44 | forum (weak; two posts give 3.44-3.45; about 31 km/h per 1000 rpm in top, matching a post's "about 20 mph per 1000 rpm"); a second specification database lists 3.44 for the sister car with the same engine and box (secondary) |
//! | tyres | 185/70 R13 radials; rims 5.5J (assumed); 1.8 / 2.0 bar (assumed) | database |
//! | top speed, 0-100 km/h | 173 km/h, 11.5 s | database (maker's figures) |
//! | turning circle | 10.6 m | database |
//! | brakes | front discs 247.5 mm, rear drums 228.6 mm (the larger of the two drum sizes the range used, assumed for the 2.3), servo; caliper pistons, wheel cylinders, linings and line pressure assumed | reference (sizes), database (kinds) |
//! | rear brake pressure valve | none: one line pressure front and rear (not verified either way) | assumed |
//! | steering | rack and pinion, unassisted (assistance an option); 4.0 turns lock to lock | database (kind); turns assumed |
//! | front suspension | double wishbones, lower arm with a tie bar, coil springs, anti-roll bar on drop links (18 mm) | reference (kind), parts (tie bar, drop links, 18 mm bar bushes) |
//! | rear suspension | live axle, two lower and two upper arms, coil springs, no Panhard rod, no anti-roll bar | reference (kind; it also mentions a rear bar, which the parts listings for these years do not show: left out, flagged), parts (upper arm bushes, lower arm bushes at body and axle; no bar or Panhard rod listed) |
//! | front spring | 275 lb/in (48.2 kN/m) at the spring | parts (a replacement listed for the V6 cars; weak) |
//! | rear spring, dampers | sized for usual ride frequencies and damping of family saloons of the time (no rate found: the rear ride-frequency check is circular) | assumed |
//! | body torsional stiffness | about 7000 Nm/deg | assumed (no figure found; usual for a steel four-door saloon of the 1970s) |
//! | drag | Cd 0.45 × 1.88 m² (area 0.81 × width × height) | estimate (no published Cd found; three-box saloons of the time measured 0.42-0.48) |
//! | suspension geometry | from the dimensions above and the layout of the kinds | estimate |
//!
//! Every coordinate below is in the chassis frame (X forward, Y up, Z right; origin on
//! the ground, mid-wheelbase, centreline); right-hand points are mirrored.

use crate::axle::{Axle, DoubleWishbone, FourLink, Suspension};
use crate::driveline::{
    BrakeParams, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive,
};
use crate::engine::EngineParams;
use crate::fem::Material;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Wheelbase and tracks [m] (database, reference).
pub const WHEELBASE: f64 = 2.579;
pub const TRACK_FRONT: f64 = 1.422;
pub const TRACK_REAR: f64 = 1.422;
/// Overall length, width and height [m] (database).
pub const LENGTH: f64 = 4.340;
pub const WIDTH: f64 = 1.700;
pub const HEIGHT: f64 = 1.362;
/// Kerb mass, four-door, full tank, no driver [kg] (database; the definition assumed) and
/// the driver [kg], counted once (as a mass item, not in the kerb mass).
pub const KERB_MASS: f64 = 1130.0;
pub const DRIVER: f64 = 75.0;

/// Published figures for the tests: the maker's top speed and 0-100 km/h, the turning
/// circle (database).
pub const TOP_SPEED_KMH: f64 = 173.0;
pub const ZERO_100: f64 = 11.5;
pub const TURNING_CIRCLE: f64 = 10.6;
/// Published engine figures (database): 79 kW (108 PS) at 5000 rpm, 177 Nm at 3000 rpm.
pub const POWER_KW: f64 = 79.4;
pub const POWER_RPM: f64 = 5000.0;
pub const TORQUE_NM: f64 = 177.0;
pub const TORQUE_RPM: f64 = 3000.0;
/// Bore and stroke [m] (reference).
pub const BORE: f64 = 0.0900;
pub const STROKE: f64 = 0.06014;

// ---- Tyres ---------------------------------------------------------------------------

/// 185/70 R13: unloaded radius (13 × 25.4 / 2 + 0.70 × 185) mm, section width [m].
pub const TYRE_RADIUS: f64 = 0.2947;
pub const TYRE_WIDTH: f64 = 0.185;
/// Inflation pressures [bar] (assumed: usual placard values of the time for this size on
/// a car of this weight).
pub const PRESSURE_FRONT: f64 = 1.8;
pub const PRESSURE_REAR: f64 = 2.0;

/// Radial rate at a pressure [N/m]: the city car's law (proportional to pressure and to
/// √(width × outside diameter), from the hatchback's derived 145/80 R13 rate), as the cup
/// hatchback uses it.
pub fn k_radial(pressure: f64) -> f64 {
    crate::cars::cup_hatchback::k_radial(pressure, TYRE_WIDTH, TYRE_RADIUS)
}

/// Mean static corner loads with the driver [N] (from the masses below; the rest test
/// prints the model's and checks them within 2 %). They set the design wheel-centre
/// heights: the unloaded radius less the tyre's deflection under them.
pub const FRONT_CORNER_LOAD: f64 = 3269.0;
pub const REAR_CORNER_LOAD: f64 = 2642.0;

/// Design wheel-centre heights [m].
pub fn wheel_centre_front() -> f64 {
    TYRE_RADIUS - FRONT_CORNER_LOAD / k_radial(PRESSURE_FRONT)
}
pub fn wheel_centre_rear() -> f64 {
    TYRE_RADIUS - REAR_CORNER_LOAD / k_radial(PRESSURE_REAR)
}

/// The fitted tyre, a period 185/70 R13 steel-belted radial, at `pressure` [bar]. No
/// force data was found for it; estimates on the hatchback's road-tyre basis (a narrow
/// 80-series radial of about 1980), moved to a 70-series tyre of the mid 1970s:
/// - reference load 3000 N (the car's static corner loads are 2.7-3.1 kN);
/// - peak friction 1.00 lateral / 1.05 longitudinal at the reference load, -0.15 per unit
///   of load above it (as the hatchback's: period radials on dry tarmac);
/// - cornering coefficient 0.20 per degree at the reference load (period radials 0.17-0.23
///   per degree; a 70-series of the time in the middle), its peak against load at 1.7
///   times the reference; slip stiffness 18 per unit slip of load;
/// - relaxation lengths about 0.55 m lateral and 0.22 m longitudinal; rolling resistance
///   0.013 (period radials 0.011-0.014);
/// - pneumatic trail 30 mm at the reference load (the hatchback's 25 mm on its shorter
///   patch, the cup's road tyre 30 mm on a similar one);
/// - radial rate from `k_radial`; only that follows the pressure here (cornering stiffness,
///   friction and rolling resistance are taken at the placard pressures and do not vary).
pub fn tyre(pressure: f64) -> TyreParams {
    let base = crate::cars::hatchback_4x4::road_tyre(k_radial(pressure));
    let fz0 = 3000.0;
    let ky2 = 1.7;
    let coef: f64 = 0.20;
    let c_alpha = coef.to_degrees() * fz0;
    TyreParams {
        radius: TYRE_RADIUS,
        fz0,
        ky1: coef.to_degrees() / (2.0 * (1.0f64 / ky2).atan()).sin(),
        ky2,
        rolling_resistance: 0.013,
        carcass_ky: c_alpha / 0.55,
        carcass_kx: 18.0 * fz0 / 0.22,
        carcass_dx: 1100.0,
        carcass_dy: 550.0,
        trail0: 0.030,
        // Contact width about 0.8 of the section (as the hatchback's and the cup's road
        // tyres).
        width: 0.150,
        // On soil: a period road radial's rib-and-groove pattern, about 30 % void
        // (passenger road tyres 25-35 %; estimate, as the hatchback 4x4's road tyre and
        // the cup hatchback's).
        tread_soil: 0.30,
        ..base
    }
}

// ---- Front suspension ----------------------------------------------------------------

/// Front corner (right side) [m]. No drawing found; laid out from the published
/// dimensions to the usual values of front-engined rear-drive saloons of the time
/// (estimate): kingpin inclination about 8.5 deg, caster 2 deg, scrub radius about +35
/// mm (positive, usual for rear-drive cars of the time), lower arm about 0.33 m, upper
/// about 0.20 m (short-long arms: camber gain in bump). The kinematics test prints the
/// model's values.
pub const LOWER_BALL_JOINT: Vector3<f64> = Vector3::new(1.2895, 0.135, 0.655);
pub const UPPER_BALL_JOINT: Vector3<f64> = Vector3::new(1.2790, 0.435, 0.610);
/// Lower arm's inner bush on the crossmember (frame node LI) and the tie bar's front mount
/// (frame node TB). The real tie bar meets the arm inboard of the ball joint; here both
/// are links to the ball joint (pin-ended links: the arm and the bar as a triangle with
/// its apex at the joint; estimate).
pub const LOWER_INNER: Vector3<f64> = Vector3::new(1.2895, 0.165, 0.330);
pub const TIE_BAR_FRONT: Vector3<f64> = Vector3::new(1.700, 0.165, 0.470);
/// Upper arm's pivots on the tower (frame nodes UF, UR). Both arms' pivot axes are level
/// in side view (estimate): no anti-dive and no pro-dive. No drawing or workshop figure for
/// the axes' inclination was found; level axes are the neutral choice for a design of the
/// time (period saloons had some anti-dive or roughly none), not one fitted to a number.
pub const UPPER_FRONT: Vector3<f64> = Vector3::new(1.390, 0.425, 0.420);
pub const UPPER_REAR: Vector3<f64> = Vector3::new(1.170, 0.425, 0.420);
/// Tie rod: outer joint on the steering arm ahead of the axle; the rack on the
/// crossmember's front (rack mount node RK) and the inner joint's offset from it. The
/// inner joint's height is where the toe change in bump is smallest (found by a search;
/// a designer's aim, no drawing found).
pub const TIE_ROD_OUTER: Vector3<f64> = Vector3::new(1.420, 0.170, 0.625);
pub const RACK: Vector3<f64> = Vector3::new(1.420, 0.200, 0.150);
pub const TIE_ROD_INNER_OFFSET: Vector3<f64> = Vector3::new(0.0, -0.006, 0.180);

/// Front coil spring: 275 lb/in at the spring (parts; weak), seated on the lower arm 0.20
/// m out from the inner bush along the arm's 0.326 m (estimate from the layout of such
/// arms: the spring between the arm's middle and its outer third, its top in the tower).
pub const FRONT_SPRING: f64 = 275.0 * 175.127;
pub const FRONT_SPRING_LEVER: f64 = 0.200 / 0.326;
/// The front coil-over is modelled at the lower ball joint (the kind's unit): the spring's
/// rate referred there, k f² (f the seat's lever ratio along the arm). Its reaction goes to
/// the spring's top in the tower (1/f of it) and, pulled the other way, to the arm's inner
/// bush ((1 − f)/f), as on the real arm (`DoubleWishbone::coilover_second`).
pub fn front_rate() -> f64 {
    FRONT_SPRING * FRONT_SPRING_LEVER.powi(2)
}

/// Front anti-roll bar: 18 mm (parts: the bar's bushes), active length 0.95 m between its
/// mounts, levers 0.22 m, drop links to the lower arms at 0.80 of the wheel's travel
/// (estimate from the layout). As force per metre of left/right wheel travel difference
/// [N/m]: the bar's torsion rate G π d⁴ / (32 L) times (link ratio / lever)². The levers'
/// bending (which softens a real bar by some tens of per cent) is left out.
pub const FRONT_BAR: f64 = 0.018;
pub fn front_arb_rate() -> f64 {
    crate::cars::cup_hatchback::bar_rate(FRONT_BAR, 0.95) * (0.80f64 / 0.22).powi(2)
}

// ---- Rear axle -----------------------------------------------------------------------

/// Rear axle (right side) [m] (estimate from the layout of the kind, no drawing found):
/// lower arm from its front pivot on the floor's side member (frame node RA), 0.515 m
/// long, to a bracket under the axle tube, rising 45 mm towards the front at ride height;
/// upper arm from the top of the differential housing (0.145 m off the centreline) forward
/// and outward at about 45 degrees in plan to a bracket on the floor (frame node UA),
/// level at ride height. Both lower arms lie in vertical planes along X.
pub const LOWER_AXLE: Vector3<f64> = Vector3::new(-1.2895, 0.175, 0.545);
pub const LOWER_PIVOT: Vector3<f64> = Vector3::new(-0.775, 0.220, 0.545);
pub const UPPER_AXLE: Vector3<f64> = Vector3::new(-1.255, 0.420, 0.145);
pub const UPPER_PIVOT: Vector3<f64> = Vector3::new(-0.985, 0.420, 0.420);
/// Rear spring on the lower arm 0.12 m ahead of the arm's axle end, its top (frame node
/// SP) straight above (estimate): lever ratio along the arm.
pub const REAR_SPRING_X: f64 = -1.1695;
pub fn rear_spring_lever() -> f64 {
    (REAR_SPRING_X - LOWER_PIVOT.x) / (LOWER_AXLE.x - LOWER_PIVOT.x)
}
/// Rear coil spring at the spring [N/m]: assumed, sized for about 1.3 Hz at the rear
/// (family saloons of the time: about 1.1-1.3 Hz front, the rear a little higher); its
/// rate referred to the arm's axle end (the unit) is k f². No rate was found for this
/// car (forum figures for replacement springs of the later sister car, 145-190 lb/in or
/// 25-33 kN/m, put it at the bottom of that range; not adopted, not for this car), so the
/// rear ride-frequency check is circular.
pub const REAR_SPRING: f64 = 25_000.0;
pub fn rear_rate() -> f64 {
    REAR_SPRING * rear_spring_lever().powi(2)
}

// ---- Masses ------------------------------------------------------------------------------

/// One lumped mass of the sprung body: label, mass [kg] and where it sits (frame nodes and
/// shares summing to 1; a base name is a symmetric pair split equally, "_l"/"_r" one side).
pub struct MassItem {
    pub label: &'static str,
    pub kg: f64,
    pub at: &'static [(&'static str, f64)],
}

const fn item(label: &'static str, kg: f64, at: &'static [(&'static str, f64)]) -> MassItem {
    MassItem { label, kg, at }
}

/// The sprung masses, item by item (estimates from typical component masses of the class;
/// the test checks each against an independent band). Positions from the layout of a
/// front-engined rear-drive saloon (estimate).
pub const MASS_ITEMS: &[MassItem] = &[
    item("engine (iron V6) dressed: manifolds, carburettor, alternator, starter, flywheel, clutch, oil", 160.0, &[("EM", 0.70), ("RL", 0.15), ("TW", 0.15)]),
    item("gearbox with bellhousing and oil", 32.0, &[("GB", 0.7), ("TF", 0.3)]),
    item("front crossmember", 12.0, &[("LI", 0.5), ("RL", 0.5)]),
    item("radiator, fan, coolant", 14.0, &[("FB", 1.0)]),
    item("battery", 15.0, &[("FT_l", 1.0)]),
    item("bonnet", 16.0, &[("FT", 0.4), ("BT", 0.3), ("TW", 0.3)]),
    item("grille and headlamps", 6.0, &[("FB", 0.5), ("FT", 0.5)]),
    item("boot lid", 12.0, &[("RT", 0.5), ("PS", 0.5)]),
    item("front doors with glass, winders, locks, trim", 44.0, &[("AM", 0.5), ("BM", 0.3), ("BB", 0.1), ("SB", 0.1)]),
    item("rear doors with glass, winders, locks, trim", 38.0, &[("BM", 0.4), ("SR", 0.2), ("WA", 0.2), ("SB", 0.1), ("CP", 0.1)]),
    item("windscreen, wipers", 15.0, &[("BT", 0.6), ("AP", 0.4)]),
    item("rear window", 9.0, &[("CP", 0.4), ("PS", 0.6)]),
    item("dashboard, heater, instruments", 22.0, &[("SC", 0.6), ("BT", 0.4)]),
    item("steering column and rack", 12.0, &[("RK", 0.5), ("SC", 0.5)]),
    item("brake servo, master cylinder, pedals", 8.0, &[("BT", 1.0)]),
    item("fuel tank (empty), pump, lines", 8.0, &[("RN", 0.5), ("RC", 0.3), ("SP", 0.2)]),
    item("fuel, full 54 l", 40.0, &[("RN", 0.5), ("RC", 0.3), ("SP", 0.2)]),
    item("front seats", 32.0, &[("SB", 0.4), ("TM", 0.3), ("BM", 0.3)]),
    item("rear bench", 18.0, &[("SR", 0.4), ("WU", 0.4), ("WA", 0.2)]),
    item("carpets, headlining, trims", 20.0, &[("TF", 0.2), ("TM", 0.3), ("WU", 0.2), ("BP", 0.15), ("CP", 0.15)]),
    item("sound deadening: bitumen pads, bulkhead and bonnet insulation", 15.0, &[("TF", 0.3), ("TM", 0.3), ("WU", 0.2), ("BT", 0.2)]),
    item("spare wheel, jack, tools", 20.0, &[("RC", 0.6), ("RN", 0.4)]),
    item("exhaust system", 18.0, &[("TM", 0.4), ("WU", 0.2), ("RN", 0.4)]),
    item("propeller shaft, two pieces, centre bearing", 10.0, &[("GB", 0.3), ("TM", 0.4), ("WU", 0.3)]),
    item("main loom, fuse box, horn, washer", 12.0, &[("SC", 0.4), ("EM", 0.3), ("SB", 0.3)]),
    item("bumpers (steel) and their mounts", 18.0, &[("FB", 0.5), ("RB", 0.5)]),
    item("rear lamps", 3.0, &[("RB", 1.0)]),
    item("brake and fuel pipes, cables, gear linkage, clips", 8.0, &[("TM", 0.4), ("SB", 0.3), ("BT", 0.3)]),
    item("driver", DRIVER, &[("SB_l", 0.13), ("TM", 0.24), ("TF", 0.03), ("BM_l", 0.47), ("AM_l", 0.13)]),
];

/// Body in white (the welded steel shell with sealer and paint, the front wings welded on;
/// not the doors, bonnet or boot lid) [kg]: assumed, the middle of the 250-310 kg usual
/// for a four-door steel saloon of this size and period. The beam model's steel is part
/// of it; the rest is spread over the shell's nodes.
pub const BODY_IN_WHITE: f64 = 280.0;

/// Unsprung masses [kg] (estimate): a front corner (stub axle and upright 6, hub and
/// 247 mm disc 9, caliper 4, 13 in steel wheel 7, 185/70 R13 tyre 8.5, shares of the arms,
/// tie bar, tie rod, spring and damper 3.5); the rear axle (housing with differential,
/// crown wheel and pinion, half shafts and oil 48, drums and hubs 2 × 6, backing plates
/// and shoes 2 × 3, wheels and tyres 2 × 15.5, half the four links 5, shares of the
/// springs and dampers 3).
pub const FRONT_CORNER_MASS: f64 = 38.0;
pub const REAR_AXLE_MASS: f64 = 105.0;

/// The mass not found by the itemisation: the published kerb mass plus the driver less
/// the items, the body in white and the unsprung masses [kg] (spread like the shell).
pub fn remainder() -> f64 {
    let items: f64 = MASS_ITEMS.iter().map(|it| it.kg).sum();
    KERB_MASS + DRIVER - items - BODY_IN_WHITE - 2.0 * FRONT_CORNER_MASS - REAR_AXLE_MASS
}

// ---- The car -----------------------------------------------------------------------------

/// The saloon with a 75 kg driver, on its fitted tyres.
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
            suspension: Suspension::DoubleWishbone(DoubleWishbone {
                wheel_centre: v(xf, wcf, TRACK_FRONT / 2.0),
                lower_ball_joint: LOWER_BALL_JOINT,
                upper_ball_joint: UPPER_BALL_JOINT,
                tie_rod_outer: TIE_ROD_OUTER,
                // The tie bar runs forward from the joint; the transverse arm inward.
                lower_front_node: "TB".into(),
                lower_rear_node: "LI".into(),
                upper_front_node: "UF".into(),
                upper_rear_node: "UR".into(),
                rack_node: "RK".into(),
                tie_rod_inner_offset: TIE_ROD_INNER_OFFSET,
                // The spring's top in the tower (CT), its reaction shared with the arm's
                // inner bush (LI) by the seat's lever ratio along the arm (see `front_rate`).
                coilover_node: "CT".into(),
                coilover_second: Some("LI".into()),
                mass: FRONT_CORNER_MASS,
                cg: v(xf, wcf, 0.680),
                inertia: v(0.55, 0.55, 0.18),
            }),
            // Assumed: usual settings of the time for a rear-drive saloon.
            static_camber_deg: 0.0,
            static_toe_in_deg: 0.10,
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::FourLink(FourLink {
                wheel_centre: v(xr, wcr, TRACK_REAR / 2.0),
                lower_axle: LOWER_AXLE,
                lower_node: "RA".into(),
                upper_axle: UPPER_AXLE,
                upper_node: "UA".into(),
                spring_node: "SP".into(),
                // Damper on the axle's lower bracket behind the tube, leaning back to the
                // body (estimate).
                damper_body: v(-1.335, 0.200, 0.480),
                damper_node: "DT".into(),
                mass: REAR_AXLE_MASS,
                // The differential's nose ahead of the tube: the mass centre 25 mm ahead
                // of the wheel centres, on the centreline (estimate).
                cg: v(xr + 0.025, wcr, 0.0),
                // Wheels, drums and hubs (about 2 × 25 kg at 0.71 m) and the tubes and
                // shafts: about 28 kg m² in roll and yaw; the differential's nose in pitch
                // (estimate).
                inertia: v(28.0, 28.5, 2.0),
            }),
            static_camber_deg: 0.0,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        // Front: the spring referred to the ball joint (`front_rate`, about 18 kN/m);
        // dampers at the wheel 900 bump / 2000 rebound N s/m, about 0.2 / 0.45 of critical
        // (assumed, usual for the class; the suspension test prints them).
        front_coilover: CoilOver {
            rate: front_rate(),
            bump_damping: 900.0,
            rebound_damping: 2_000.0,
            bump_gap: 0.070,
            bump_rate: 100_000.0,
            droop_gap: 0.080,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // Rear: the spring referred to the lower arm's axle end (`rear_rate`); the dampers
        // on the axle at about the wheel's travel, 750 bump / 1700 rebound N s/m (about
        // 0.2 / 0.45 of critical; assumed); the axle's bump and droop stops in them.
        rear_coilover: CoilOver {
            rate: rear_rate(),
            bump_damping: 750.0,
            rebound_damping: 1_700.0,
            bump_gap: 0.080,
            bump_rate: 100_000.0,
            droop_gap: 0.100,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        front_arb: front_arb_rate(),
        rear_arb: 0.0,
        tyre_front: tyre(PRESSURE_FRONT),
        tyre_rear: tyre(PRESSURE_REAR),
        // 185/70 R13: section height 130 mm, the carcass bottoms at about 85 % of it.
        rim: Rim {
            bottoming: 0.110,
            k: 1.0e6,
            c: 3.0e3,
            mu: 0.5,
            max: 50.0e3,
        },
        engine: engine(),
        drive: DriveLayout {
            // Longitudinal engine, clockwise seen from the front.
            crank_axis: -Vector3::x(),
            engine_mounts: ["EM_r", "EM_l", "GB_r", "GB_l"].map(String::from).to_vec(),
            driven_axle: 1,
            // Final drive in the live axle: its reaction acts on the axle and reaches the
            // body through the four links.
            drive: FinalDrive {
                diff: DiffKind::Open,
                mount: DiffMount::Axle,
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
            cla_rear: 0.12,
            centre_of_pressure: v(0.10, 0.60, 0.0),
        },
        // Rack travel from the turning circle, 10.6 m (see the steering test); 4.0 turns
        // lock to lock (assumed). Arms ahead of the axle: the rack moves right for a right
        // turn (positive).
        steering: Steering {
            rack_travel: STEER_TRAVEL,
            rack_per_rad: 2.0 * STEER_TRAVEL / (4.0 * std::f64::consts::TAU),
            tau: 0.03,
        },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Rack travel at full lock [m], each way: set so the outer wheel's lock gives the
/// published 10.6 m turning circle (kerb to kerb, taken as 2 (wheelbase / sin(outer) + half
/// the tyre width)): an outer lock of about 29.7 deg. Four turns lock to lock (estimate:
/// unassisted racks of the class).
pub const STEER_TRAVEL: f64 = 0.0685;
/// Drag coefficient (estimate: three-box saloons of the time measured 0.42-0.48 in
/// period wind-tunnel tests; the middle) and frontal area from the published width and
/// height: about 0.81 of their product, the usual ratio for saloons of the time
/// (estimate).
pub const DRAG_COEFFICIENT: f64 = 0.45;
pub fn frontal_area() -> f64 {
    0.81 * WIDTH * HEIGHT
}

// ---- Engine and driveline ----------------------------------------------------------------

/// Firing angles of a 60-degree V6 with three crank throws (each shared by two
/// cylinders, pins offset to suit): evenly every 120 deg.
pub const FIRING_V6: [f64; 6] = [0.0, 120.0, 240.0, 360.0, 480.0, 600.0];

/// The 2.3 V6: 79 kW (108 PS) at 5000 rpm and 177 Nm at 3000 rpm (published); the rest of
/// the curve an estimate in the shape of period curves of two-valve pushrod engines with a
/// single carburettor: broad and flat across the middle (about 88 % of the peak torque at
/// 1500 rpm); past the power peak, where the twin-choke carburettor and the ports limit
/// the filling, power falls to about 93 % at 1.1 and 80 % at 1.2 times the power peak's
/// speed and to about 57 % at 1.3 times, the same fall as the city car's table (the
/// repository's estimate for a period pushrod engine with one carburettor). Derived from
/// that shape alone, not from the top speed.
pub fn engine() -> EngineParams {
    EngineParams {
        id: "2.3v6",
        name: "2.3 V6 / 108 PS",
        wot: vec![
            (0.0, 90.0),     // extrapolated (below idle)
            (500.0, 115.0),  // extrapolated (below idle)
            (1000.0, 140.0), // estimate
            (1500.0, 155.0), // estimate
            (2000.0, 165.0), // estimate
            (2500.0, 173.0), // estimate
            (3000.0, 177.0), // published peak torque
            (3500.0, 176.0), // estimate
            (4000.0, 172.0), // estimate
            (4500.0, 164.0), // estimate
            (5000.0, 151.6), // published peak power (79.4 kW)
            (5500.0, 128.2), // extrapolated: 93 % of peak power
            (6000.0, 101.1), // extrapolated: 80 %
            (6500.0, 66.5),  // extrapolated: 57 %
        ],
        // The roadster's closed-throttle friction and pumping scaled by displacement (the
        // same motoring mean effective pressure, as the other cars).
        friction: [13.8, 0.0287, 2.3e-5],
        // Crank, flywheel and clutch of a 2.3 l V6 (estimate).
        inertia: 0.15,
        idle_rpm: 800.0,
        idle_base: 0.12,
        idle_gain: 0.6,
        idle_max: 0.40,
        // No limiter was fitted. The valve train's limit is taken as 6000 rpm, a plain
        // assumption (no period red line found); the fuel cut over a band stands in for
        // the engine running out of breath there.
        limiter_rpm: 6000.0,
        limiter_band: 200.0,
        manifold_tau: 0.05,
        throttle_flow_k: 0.5,
        cylinders: 6,
        firing_deg: &FIRING_V6,
    }
}

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        // Brochure: 3.65, 1.97, 1.37, 1.00, reverse 3.66; final drive 3.44 (forum, weak).
        ratios: vec![3.65, 1.97, 1.37, 1.00],
        reverse: 3.66,
        final_drive: 3.44,
        // In-line box with a layshaft and a hypoid final drive, top gear direct: the same
        // efficiencies as the roadster's in-line box with a direct gear (estimate, kept
        // consistent with it). Rolling resistance is constant with speed in the tyre model,
        // as for every car.
        efficiency_indirect: 0.92,
        efficiency_direct: 0.95,
        direct_gear: Some(4),
        spin_loss: 0.04,
        // About 1.5 times peak torque (estimate).
        clutch_capacity: 260.0,
        auto_clutch: true,
        launch_bite_rpm: 1200.0,
        launch_full_rpm: 2600.0,
        drive_lo_rpm: 800.0,
        drive_hi_rpm: 1200.0,
        sync_rpm: 100.0,
        takeup_slip_rpm: 1200.0,
        lsd_preload: 0.0,
        lsd_ramp: 0.0,
        lsd_ramp_coast: 0.0,
        lsd_viscous: 0.0,
        lsd_viscous_max: 0.0,
        constraint_tau: 0.004,
        // H-pattern change by hand.
        upshift_cut: 0.25,
        downshift_neutral: 0.15,
        engage_time: 0.25,
        auto_blip: true,
        upshift_sync_cut: 0.5,
        // 13 in steel wheel and 185/70 R13 tyre (about 0.60 kg m²), hub and disc or drum
        // (estimate). Rear: half shaft, and half of the propeller shaft (about 0.004 kg m²
        // at its speed) and the pinion, crown wheel and carrier (about 0.03 kg m² at the
        // carrier), referred to the wheels by the final drive's ratio squared: about 0.04
        // per wheel (estimate).
        wheel_inertia_front: 0.68,
        wheel_inertia_rear: 0.72 + 0.5 * (0.004 * 3.44 * 3.44 + 0.03),
        crash_box: None,
    }
}

/// Brake hardware: front disc 247.5 mm and rear drum 228.6 mm (reference); the rest
/// assumed and flagged.
pub mod brake_hw {
    /// Line pressure at full pedal with the vacuum servo [Pa] (assumed: about the servo's
    /// run-out in a hard stop).
    pub const LINE_PRESSURE: f64 = 100.0e5;
    /// Front: solid 247.5 mm disc (reference), pad height 45 mm, fixed caliper with two
    /// 54 mm pistons (assumed, usual for the class).
    pub const DISC_RADIUS: f64 = 0.12375;
    pub const PAD_HEIGHT: f64 = 0.045;
    pub const FRONT_PISTON: f64 = 0.054;
    /// Rear: 228.6 mm (9 in) drum (reference), 19.05 mm (3/4 in) wheel cylinder (assumed).
    pub const DRUM_RADIUS: f64 = 0.1143;
    pub const WHEEL_CYLINDER: f64 = 0.01905;
    /// Lining friction 0.38 and the leading-trailing drum's shoe factor 2.0 at it
    /// (assumed, as the other cars).
    pub const MU: f64 = 0.38;
    pub const SHOE_FACTOR: f64 = 2.0;

    fn area(d: f64) -> f64 {
        std::f64::consts::PI / 4.0 * d * d
    }
    /// Front brake torque per wheel at full pedal [Nm]: two pistons pressing two pads,
    /// 2 μ p A r_eff.
    pub fn front_torque() -> f64 {
        2.0 * MU * LINE_PRESSURE * area(FRONT_PISTON) * (DISC_RADIUS - PAD_HEIGHT / 2.0)
    }
    /// Rear brake torque per wheel at full pedal [Nm]: shoe factor × p A × r.
    pub fn rear_torque() -> f64 {
        SHOE_FACTOR * LINE_PRESSURE * area(WHEEL_CYLINDER) * DRUM_RADIUS
    }
}

pub fn brakes() -> BrakeParams {
    // One line pressure front and rear (assumed: no pressure limiting valve; not verified
    // either way). Handbrake on the rear drums by lever and cables (`handbrake_hw`, an
    // estimated linkage): about 874 Nm per wheel.
    BrakeParams {
        front_max: brake_hw::front_torque(),
        rear_max: brake_hw::rear_torque(),
        handbrake_max: crate::driveline::handbrake_hw::drum_torque(brake_hw::SHOE_FACTOR, brake_hw::DRUM_RADIUS),
        handbrake_axle: 1,
    }
}

// ---- Body ----------------------------------------------------------------------------

/// Sections of the equivalent beam frame, as the other unibody cars': sized to the
/// assumed torsional stiffness (about 7000 Nm/deg between the front spring tops and the
/// rear spring tops and arm pivots; see the module header).
pub fn frame_params() -> FrameParams {
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.055,
        main_wall: 0.0011,
        secondary_size: 0.038,
        secondary_wall: 0.0008,
        panel_thickness: 0.00020,
    }
}

pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["CT".into(), "SP".into()],
        contact: BodyContact {
            // Underbody: front panel, crossmember and sump (20 mm below the lower arms'
            // inner bushes: the lowest sprung point), tie bar mounts, sills, floor, arm
            // pivots, rear rails; upper body: front panel, roof, pillars, boot.
            // (The spring towers' tops, the scuttle's ends, the rear arches' tops and the
            // C pillars' feet were points until the skin's were added. They lie 29, 13,
            // 20 and 16 cm inside the others and the tyres, measured as at `skin`
            // below, and the list holds 20 pairs: 14 here and 6 on the skin.)
            // The sills' points are their undersides, 0.144 m off the road at the design
            // ride height: the nodes are the sill sections' centres (0.22 m, 0.24 m at
            // the rear arch), the undersides 75 and 95 mm below them. Basis: assumed
            // level with the lowest point under the crossmember (`LI` less 20 mm);
            // no published ground clearance or sill height was found. The
            // game draws its sills at this height.
            points: [
                ("FB", 0.0),
                ("LI", -0.020),
                ("TB", 0.0),
                ("BB", -0.075),
                ("SB", -0.075),
                ("SR", -0.095),
                ("RA", 0.0),
                ("RN", 0.0),
                ("RB", 0.0),
                ("FT", 0.0),
                ("AP", 0.0),
                ("BP", 0.0),
                ("CP", 0.0),
                ("RT", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
            .to_vec(),
            // Outer skin where it stands out past the frame (measured from our mesh,
            // `vehicles::build_driven_saloon` on the physics' wheel centres at rest: over
            // 3000 directions the skin vertex furthest past these points and the tyres,
            // taken in turn; the model has no door mirrors): the front wing's top front
            // corner (26.2 cm past before), the rear wing's top rear corner (18.9), the
            // rear valance's lower edge (17.8), the rear bumper's end, low (12.2), the
            // front bumper's end (12.1), the bonnet's front edge on the centreline
            // (11.0). Furthest left: 6.2 cm (the front wing's lower edge ahead of the
            // wheel). The last
            // pair is on the centreline (`FT` is at z = 0.560), so its two points share
            // one place: twice the stiffness and twice the load limit of any other
            // point there, accepted as the bonnet edge's one point.
            skin: [
                ("FT", [-0.013, -0.001, 0.277]),
                ("RT", [0.065, -0.126, 0.206]),
                ("RB", [0.015, -0.218, -0.253]),
                ("RB", [0.085, -0.051, 0.145]),
                ("FB", [0.040, 0.067, 0.198]),
                ("FT", [0.075, 0.084, -0.560]),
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

/// The unibody as a coarse equivalent beam frame with its lumped masses.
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
        ("FT", 0.05),
        ("RL", 0.07),
        ("TW", 0.06),
        ("BB", 0.08),
        ("BT", 0.08),
        ("SB", 0.08),
        ("SR", 0.07),
        ("TM", 0.06),
        ("TF", 0.05),
        ("AP", 0.04),
        ("BP", 0.05),
        ("CP", 0.04),
        ("PS", 0.04),
        ("RM", 0.03),
        ("WA", 0.05),
        ("SP", 0.03),
        ("RN", 0.03),
        ("RT", 0.02),
        ("RB", 0.02),
    ] {
        f.mass_sym(node, shell * share, "body shell (non-structural share)");
        f.mass_sym(node, rest * share, "remainder to the published kerb mass");
    }
    f
}

/// The frame's nodes, members and panels (no masses).
fn structure() -> FrameDef {
    use TubeKind::{Main as M, Secondary as S};
    let mut f = FrameDef::default();
    f.torsion_nodes = Some(("CT".into(), ["SP".into(), "RA".into()]));
    let xf = WHEELBASE / 2.0;
    let p = |f: &mut FrameDef, name: &str, q: Vector3<f64>| f.node(name, q.x, q.y, q.z);
    // ---- Nodes (right side; mirrored; z = 0 a centre node) -------------------------
    // Front end.
    f.node("FB", 2.000, 0.340, 0.520); // front crossmember / bumper mount
    f.node("FT", 1.950, 0.720, 0.560); // front panel top
    f.node("RL", xf, 0.330, 0.470); // front rail at the crossmember's end
    f.node("TW", xf, 0.700, 0.500); // spring tower top on the inner wing
                                    // The front spring's top in the tower, straight above its seat on the lower arm.
    f.node(
        "CT",
        xf,
        0.620,
        LOWER_INNER.z + FRONT_SPRING_LEVER * (LOWER_BALL_JOINT.z - LOWER_INNER.z),
    );
    p(&mut f, "LI", LOWER_INNER); // lower arm inner bush (crossmember)
    p(&mut f, "TB", TIE_BAR_FRONT); // tie bar front mount
    p(&mut f, "UF", UPPER_FRONT); // upper arm front pivot (tower)
    p(&mut f, "UR", UPPER_REAR); // upper arm rear pivot (tower)
    p(&mut f, "RK", RACK); // steering rack mount (crossmember front)
    f.node("EM", 1.200, 0.420, 0.330); // engine mount on the crossmember
    f.node("GB", 0.550, 0.260, 0.150); // gearbox crossmember mount
                                       // Bulkhead and A pillars.
    f.node("BB", 0.820, 0.220, 0.760); // sill front
    f.node("BT", 0.820, 0.880, 0.680); // scuttle
    f.node("TF", 0.820, 0.220, 0.0); // floor front centre (tunnel)
    f.node("SC", 0.820, 0.880, 0.0); // scuttle centre
    f.node("AM", 0.820, 0.620, 0.740); // hinge pillar at the door hinges
    f.node("AP", 0.250, 1.300, 0.640); // A pillar top
    f.node("RF", 0.250, HEIGHT, 0.0); // roof front centre
                                      // B pillar, rear doors, C pillar.
    f.node("SB", -0.200, 0.220, 0.760); // sill at the B pillar
    f.node("BM", -0.200, 0.880, 0.720); // B pillar at the waist
    f.node("BP", -0.200, 1.330, 0.660); // B pillar top
    f.node("RM", -0.200, HEIGHT, 0.0);
    f.node("TM", -0.200, 0.220, 0.0); // floor centre under the front seats
    f.node("SR", -0.780, 0.240, 0.750); // sill end, arch front
    f.node("WU", -0.780, 0.240, 0.0); // rear floor crossmember centre (under the bench)
    p(&mut f, "RA", LOWER_PIVOT); // lower arm front pivot (floor side member)
    p(&mut f, "UA", UPPER_PIVOT); // upper arm bracket (floor)
    f.node("SP", REAR_SPRING_X, 0.470, LOWER_AXLE.z); // rear spring top (side member)
    f.node("WA", -1.250, 0.700, 0.660); // rear arch top
    f.node("CP", -0.950, 1.300, 0.640); // C pillar top (roof's rear end)
    f.node("RR", -0.950, 1.330, 0.0);
    f.node("PS", -1.450, 0.950, 0.620); // C pillar foot, parcel shelf's rear edge
    f.node("PC", -1.450, 0.950, 0.0);
    f.node("DT", -1.390, 0.560, 0.470); // rear damper top
    f.node("RN", -1.700, 0.380, 0.540); // rear rail (boot floor side)
    f.node("RC", -1.700, 0.380, 0.0); // boot floor crossmember centre
    f.node("RB", -2.200, 0.420, 0.660); // rear panel bottom
    f.node("RT", -2.180, 0.880, 0.640); // boot's rear top

    // ---- Members ---------------------------------------------------------------------
    // Front end: rails, aprons, towers and the front panel as closed or double-skinned
    // boxes (main sections); the bolted crossmember carrying the engine and the lower
    // arms; the towers carrying the upper arms and the springs.
    f.tube("FB", "FT", M);
    f.cross("FB", "FB", M);
    f.cross("FT", "FT", S);
    f.tube("FB", "RL", M);
    f.tube("FT", "TW", M);
    f.tube("RL", "TW", M);
    f.tube("TW", "CT", S);
    f.tube("RL", "CT", S);
    f.tube("CT", "UF", S);
    f.tube("CT", "UR", S);
    f.tube("UF", "TW", S);
    f.tube("UR", "TW", S);
    f.tube("UF", "UR", S);
    f.tube("UF", "RL", S);
    f.tube("UR", "RL", S);
    f.tube("RL", "LI", M);
    f.cross("LI", "LI", M);
    f.tube("LI", "EM", S);
    f.tube("EM", "RL", S);
    f.cross("EM", "EM", S);
    f.tube("FB", "TB", S);
    f.tube("RL", "TB", S);
    f.tube("TB", "LI", S);
    f.tube("RK", "LI", S);
    f.tube("RK", "TB", S);
    f.cross("RK", "RK", S);
    f.tube("RL", "BB", M);
    f.tube("LI", "BB", M);
    f.tube("TW", "BT", S);
    // Bulkhead, scuttle, A pillars, windscreen frame.
    f.tube("BB", "AM", S);
    f.tube("AM", "BT", S);
    f.tube("BT", "SC", S);
    f.tube("BB", "TF", M);
    f.tube("TF", "SC", S);
    f.tube("RK", "BT", S);
    f.tube("BT", "AP", M); // A pillar (closed box)
    f.tube("AP", "RF", S);
    // Gearbox crossmember on the floor.
    f.tube("GB", "TF", S);
    f.tube("GB", "BB", S);
    f.tube("GB", "TM", S);
    f.cross("GB", "GB", S);
    // Roof.
    f.tube("AP", "BP", S);
    f.tube("BP", "RM", S);
    f.tube("RF", "RM", S);
    f.tube("BP", "CP", S);
    f.tube("CP", "RR", S);
    f.tube("RM", "RR", S);
    // Sills, floor, B pillars.
    f.tube("BB", "SB", M);
    f.tube("SB", "SR", M);
    f.tube("SB", "BM", M); // B pillar (closed box)
    f.tube("BM", "BP", M);
    f.tube("TF", "TM", M);
    f.tube("TM", "WU", M);
    f.tube("SB", "TM", M);
    f.tube("SR", "WU", M);
    // Rear: arches, side members with the arm and spring brackets, C pillars, the
    // parcel shelf's rear edge, the boot.
    f.tube("SR", "RA", M);
    f.tube("RA", "WU", S);
    f.tube("RA", "UA", S);
    f.tube("UA", "WU", S);
    f.tube("RA", "SP", M);
    f.tube("SP", "UA", S);
    f.tube("SR", "WA", S);
    f.tube("SP", "WA", S);
    f.tube("WA", "PS", M);
    f.tube("CP", "PS", M); // C pillar (closed box)
    f.tube("PS", "PC", S);
    f.tube("RR", "PC", S);
    f.tube("WA", "DT", S);
    f.tube("SP", "DT", S);
    f.tube("DT", "PS", S);
    f.tube("SP", "RN", M);
    f.tube("DT", "RN", S);
    f.tube("RN", "RB", M);
    f.tube("RN", "RC", M);
    f.tube("RB", "RT", S);
    f.tube("PS", "RT", S);
    f.cross("RB", "RB", M);
    f.cross("RT", "RT", S);
    f.cross("WA", "WA", S);
    f.cross("SP", "SP", S);

    // ---- Steel panels (shear) ----------------------------------------------------------
    f.panel(["BB", "SB", "TM", "TF"]); // front floor
    f.panel(["SB", "SR", "WU", "TM"]); // rear floor
    f.panel(["RA", "RN", "RC", "WU"]); // boot floor (over the axle)
    f.panel(["BB", "BT", "SC", "TF"]); // bulkhead
    f.panel(["RL", "TW", "BT", "BB"]); // inner wing / apron
    f.panel(["FB", "FT", "TW", "RL"]); // front apron
    f.panel(["AP", "BP", "RM", "RF"]); // roof front
    f.panel(["BP", "CP", "RR", "RM"]); // roof rear
    f.panel(["SR", "WA", "PS", "CP"]); // rear quarter
    f.panel(["RA", "SP", "WA", "SR"]); // rear arch
    f.panel(["SP", "RN", "RT", "PS"]); // rear wing / boot side
    f.panel(["WA", "PS", "PC", "WU"]); // rear seat back and parcel shelf (bulkhead)

    f
}
