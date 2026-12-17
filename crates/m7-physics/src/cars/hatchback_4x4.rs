//! The hatchback 4x4: a small 1980s three-door hatchback with part-time four-wheel drive.
//! Steel unibody; transverse front engine and gearbox driving the front wheels; a rear
//! drive take-off beside the gearbox and a three-piece propeller shaft (two centre
//! bearings, sprung) to a rigid rear axle with the differential in it (unsprung, offset to
//! one side); rear drive selected by a lever, no centre differential, open differentials
//! front and rear. MacPherson struts with coil springs in front; longitudinal leaf
//! springs and separate dampers behind the axle at the rear. Front discs, rear drums,
//! unassisted rack. Fuel tank ahead of the rear axle, spare wheel in the engine bay.
//!
//! # Measurements and where they come from
//!
//! Source kinds: **sheet** = factory dimension sheet supplied by the owner; **chart** =
//! factory engine chart supplied by the owner, digitised; **cutaway** = factory cutaway
//! drawing supplied by the owner (layout only); **database** = a published specification
//! database (period factory figures as listed there); **forum** = an owners' forum post
//! quoting a manual (weak); **secondary** = a secondary-source summary supplied by the
//! owner (unverified); **derived** = computed here from hardware dimensions (the formula
//! is at the value); **estimate** = estimated from geometry, component masses or physics;
//! **assumed** = no source found, a typical value for the kind of part, flagged.
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, overhangs | 3390 mm, 585 / 635 mm | sheet |
//! | wheelbase | 2170 mm | sheet |
//! | width, height | 1485 mm, 1461 mm | sheet |
//! | track front / rear | 1254 / 1258 mm | sheet (secondary gives 1265: the sheet is kept) |
//! | tyres | 145/80 R13 on 4.5J rims, radius 281 mm unloaded, 262 mm loaded; 1.8 / 2.0 bar | sheet, database, secondary |
//! | tyre radial rate | 120 kN/m front, 133 kN/m rear | derived (loaded radius at the front corner load; rear by pressure) |
//! | ground clearance | about 180 mm | owner |
//! | kerb mass | 740 kg (taken without driver) | database (secondary says about 800 kg, 58/42: not used) |
//! | engine | 965 cc, 35.5 kW at 5500-5600 rpm, 6.9 daNm at 3500 | chart, database |
//! | gear ratios 1-5 | 3.909, 2.056, 1.344, 0.978, 0.780 | secondary, forum (weak) |
//! | reverse | 3.7 | assumed |
//! | final drive | 5.455 (60/11) | secondary, forum (weak) |
//! | rear final drive | 5.455, propeller shaft at gearbox-output speed | assumed (overall ratio front = rear is required by the rigid coupling) |
//! | top speed, 0-100 km/h | 134-135 km/h, 18.1 s | database |
//! | fuel tank | 35 l, ahead of the rear axle | database, cutaway |
//! | turning circle | 9.7 m | database |
//! | steering | unassisted rack, 3.5 turns lock to lock | cutaway / assumed |
//! | front suspension | struts, lower arms with compression/tension rods, no anti-roll bar | cutaway, secondary |
//! | front coil | 9.8 mm wire, 101 mm OD, 350 mm free, 6 active coils: 20.1 kN/m | secondary, derived |
//! | rear leaf | 715 × 70 mm; 2 leaves × 4.5 mm assumed: 23.5 kN/m | secondary, derived, assumed |
//! | dampers | 900 / 1800 front, 1100 / 2200 rear N s/m (bump / rebound) | secondary (estimate there) |
//! | brakes | discs 227 × 10.8 mm, 48 mm piston; drums 185 × 35 mm; torques | secondary, derived (pedal, master cylinder, linings, wheel cylinder assumed) |
//! | mass distribution, CG height | from the component masses below | estimate |
//! | body torsional stiffness | about 5500 Nm/deg | secondary source's range 4500-6000 (unverified), value in it assumed |
//! | drag area | Cd 0.42 × 1.80 m² | estimate (no published Cd found for this body) |
//! | tyre characteristics | period narrow radial | assumed (no measured data found) |
//! | suspension geometry | from the cutaway's layout and the sheet's dimensions | estimate |
//!
//! Every coordinate below is in the chassis frame (X forward, Y up, Z right; origin on
//! the ground, mid-wheelbase, centreline); right-hand points are mirrored.

use crate::axle::{Axle, LeafAxle, MacPherson, StrutFriction, Suspension};
use crate::driveline::{BrakeParams, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive, Transfer};
use crate::engine::EngineParams;
use crate::fem::Material;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Wheelbase and tracks [m] (sheet).
pub const WHEELBASE: f64 = 2.170;
pub const TRACK_FRONT: f64 = 1.254;
pub const TRACK_REAR: f64 = 1.258;
/// Unloaded tyre radius, 145/80 R13: (13 × 25.4 + 2 × 0.80 × 145) / 2 mm.
pub const TYRE_RADIUS: f64 = 0.2811;

/// Loaded static radius, 262 mm (secondary source, unverified), and the inflation
/// pressures 1.8 bar front / 2.0 bar rear (same source).
pub const LOADED_RADIUS: f64 = 0.262;
pub const PRESSURE_FRONT: f64 = 1.8;
pub const PRESSURE_REAR: f64 = 2.0;
/// Mean static front corner load with the driver [N] (from the masses below; the rest
/// test prints it). The front tyre's radial rate is set from it: it deflects the tyre
/// from the unloaded to the loaded static radius.
pub const FRONT_CORNER_LOAD: f64 = 2260.0;
/// Radial rate of the front tyre [N/m]: 2260 N / 19 mm.
pub const K_RADIAL_FRONT: f64 = FRONT_CORNER_LOAD / (TYRE_RADIUS - LOADED_RADIUS);
/// The rear tyre's, scaled by inflation pressure (a radial tyre's vertical rate is
/// nearly proportional to its inflation pressure; estimate).
pub const K_RADIAL_REAR: f64 = K_RADIAL_FRONT * PRESSURE_REAR / PRESSURE_FRONT;

/// Shear modulus of spring steel [Pa].
pub const G_SPRING_STEEL: f64 = 79.3e9;
/// Young's modulus of spring steel [Pa].
pub const E_SPRING_STEEL: f64 = 206.0e9;

/// Front coil spring (secondary source, unverified): 9.8 mm wire, 101 mm outside
/// diameter, 350 mm free length, about 6 active coils.
pub const COIL_WIRE: f64 = 0.0098;
pub const COIL_OUTSIDE: f64 = 0.101;
pub const COIL_FREE_LENGTH: f64 = 0.350;
pub const COIL_ACTIVE: f64 = 6.0;

/// Rate of a helical compression spring, G d⁴ / (8 D³ n), D the mean coil diameter
/// [N/m].
pub fn coil_rate(wire: f64, outside: f64, active: f64) -> f64 {
    let d_mean = outside - wire;
    G_SPRING_STEEL * wire.powi(4) / (8.0 * d_mean.powi(3) * active)
}

/// Rear leaf (secondary source, unverified): 715 mm long (eye to eye), 70 mm wide. Leaf
/// count and thickness are unknown: two leaves of 4.5 mm (assumed), the thickness that
/// gives a static bending stress of about 500 MPa at the rear corner's sprung load (a
/// usual design value for a leaf spring at static load), with a 70 mm centre clamp
/// (assumed).
pub const LEAF_LENGTH: f64 = 0.715;
pub const LEAF_WIDTH: f64 = 0.070;
pub const LEAF_COUNT: f64 = 2.0;
pub const LEAF_THICKNESS: f64 = 0.0045;
pub const LEAF_CLAMP: f64 = 0.070;

/// Vertical rate of a semi-elliptic leaf spring at its seat, loaded at the centre and
/// simply supported at its eyes, leaves graduated (equal stress): 8 E n b t³ / (3 L³),
/// L the effective length (the clamp's two thirds are ineffective) [N/m].
pub fn leaf_rate(length: f64, width: f64, count: f64, thickness: f64, clamp: f64) -> f64 {
    let l = length - 2.0 / 3.0 * clamp;
    8.0 * E_SPRING_STEEL * count * width * thickness.powi(3) / (3.0 * l.powi(3))
}

/// Strut top mount (frame node ST, right side) and the strut's lower point on its axis
/// (on the hub carrier) [m].
pub const STRUT_TOP: Vector3<f64> = Vector3::new(1.060, 0.720, 0.470);
pub const STRUT_LOWER: Vector3<f64> = Vector3::new(1.0767, 0.330, 0.548);

/// The point on the strut axis `d` below the top mount (right side) [m].
pub fn strut_point(d: f64) -> Vector3<f64> {
    STRUT_TOP + (STRUT_LOWER - STRUT_TOP).normalize() * d
}

/// Tie rod inner joint relative to the rack mount node (right side) [m].
pub const TIE_ROD_INNER_OFFSET: Vector3<f64> = Vector3::new(0.0, 0.016, 0.060);

/// Engine chart points as read off the factory chart (rpm, kW from the power curve, daNm
/// from the torque curve), for the check of the torque table. Read at the curves' centre
/// lines; the reading uncertainty is about ±0.3 kW and ±0.1 daNm.
pub const CHART_POWER_KW: [(f64, f64); 7] =
    [(2200.0, 14.7), (3000.0, 21.2), (4000.0, 29.0), (4500.0, 31.9), (5000.0, 34.2), (5500.0, 35.5), (5700.0, 35.2)];
pub const CHART_TORQUE_DANM: [(f64, f64); 6] = [(2000.0, 6.3), (3000.0, 6.9), (3500.0, 6.95), (4000.0, 6.9), (5000.0, 6.4), (5700.0, 5.8)];

/// A set of tyres the car can wear (all 145 R13 on the 4.5J rims). A set is one
/// `TyreParams` per axle for the reference dry tarmac surface; the terrain's friction
/// scale multiplies its peak and sliding forces. On soil the set's size, rate and tread
/// factor (`tread_soil`) decide (see `soil` and docs/design.md); snow is not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TyreSet {
    /// Period factory fitment: 145 R13 M+S (mud and snow), block tread.
    MudAndSnow,
    /// A road-pattern 145/80 R13 radial of the period.
    Road,
}

impl TyreSet {
    pub const ALL: [TyreSet; 2] = [TyreSet::MudAndSnow, TyreSet::Road];

    pub fn name(self) -> &'static str {
        match self {
            TyreSet::MudAndSnow => "145 R13 M+S (block tread)",
            TyreSet::Road => "145/80 R13 road",
        }
    }

    /// Front and rear tyres of the set (the rear at its higher pressure).
    pub fn tyres(self) -> (TyreParams, TyreParams) {
        let f = match self {
            TyreSet::MudAndSnow => mud_and_snow_tyre,
            TyreSet::Road => road_tyre,
        };
        (f(K_RADIAL_FRONT), f(K_RADIAL_REAR))
    }
}

/// The tyres the car is built with: the factory's M+S fitment.
pub const FITTED_TYRES: TyreSet = TyreSet::MudAndSnow;

/// The hatchback 4x4 with a 75 kg driver, lever out (front drive), on its fitted tyres.
pub fn params() -> CarParams {
    params_with_tyres(FITTED_TYRES)
}

/// The hatchback 4x4 on the given tyre set.
pub fn params_with_tyres(tyres: TyreSet) -> CarParams {
    let (tyre_front, tyre_rear) = tyres.tyres();
    let v = Vector3::new;
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    // Design wheel-centre heights: the loaded static radius in front; at the rear the
    // unloaded radius less the rear corner load (about 1.76 kN) over the rear tyre's rate.
    let wc_f = LOADED_RADIUS;
    let wc_r = 0.268;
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
            suspension: Suspension::MacPherson(MacPherson {
                wheel_centre: v(xf, wc_f, TRACK_FRONT / 2.0),
                // Lower arm (transverse arm with its compression/tension rod, secondary
                // source): 0.29 m pivot axis to ball joint, about 7 deg down outboard at
                // ride height. The ball joint sits 112 mm below the wheel centre, inside
                // the disc's 113 mm radius; the pivots 185-190 mm off the ground, which
                // with the sump sets the ground clearance. (The cutaway does not resolve
                // the arm's angle; estimate.)
                lower_ball_joint: v(xf, 0.150, 0.575),
                // Steering arm behind the axle, rack on the bulkhead side.
                tie_rod_outer: v(0.950, 0.300, 0.560),
                lower_front_node: "AF".into(),
                lower_rear_node: "AR".into(),
                rack_node: "RK".into(),
                // Inner joint placed for least bump steer (see the kinematics test).
                tie_rod_inner_offset: TIE_ROD_INNER_OFFSET,
                top_node: "ST".into(),
                // On the strut axis, 8 mm outboard of the steering axis (lower ball joint
                // to top mount): kingpin inclination about 10 deg, caster about 2.5 deg.
                strut_lower: STRUT_LOWER,
                // Lower spring seat on the strut axis, 252 mm below the top mount: the
                // installed length of the 350 mm free coil under its static load (about
                // 1970 N / 20.1 kN/m = 98 mm compression).
                spring_seat: strut_point(0.252),
                // Assumed: PTFE-lined rod guide and piston band, mu 0.06; guide 200 mm
                // below the top mount, piston 180 mm below the guide at ride height (the
                // usual overlap of a strut insert; 100 mm left at full droop).
                friction: StrutFriction { mu: 0.06, top_to_guide: 0.20, guide_to_piston: 0.18, v0: 0.01 },
                // Hub carrier and strut tube, hub, disc, wheel and tyre, half the arm,
                // tie rod and drive shaft (estimate).
                mass: 27.0,
                cg: v(xf, 0.262, 0.600),
                inertia: v(0.40, 0.40, 0.12),
            }),
            static_camber_deg: 0.5,
            static_toe_in_deg: 0.05,
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::LeafAxle(LeafAxle {
                wheel_centre: v(xr, wc_r, TRACK_REAR / 2.0),
                // Overslung leaves, seats on top of the axle tube, centred on the 715 mm
                // leaf (eye ahead, shackle behind; centring assumed).
                seat: v(xr, 0.330, 0.500),
                eye_node: "LE".into(),
                shackle_node: "LS".into(),
                windup_node: "WU".into(),
                windup_drop: 0.12,
                // From the leaf's dimensions (see `leaf_rate`): about 23.5 kN/m. The
                // secondary source's estimate, 22-26 kN/m, agrees; its "1.3-1.4 Hz" does
                // not follow from it with this car's rear corner mass (the rest test
                // prints the frequency).
                leaf_rate: leaf_rate(LEAF_LENGTH, LEAF_WIDTH, LEAF_COUNT, LEAF_THICKNESS, LEAF_CLAMP),
                // Assumed: multi-leaf spring, inter-leaf friction about 8 % of the load.
                interleaf_friction: 0.08,
                friction_v0: 0.01,
                // Dampers behind the axle, leaning back (cutaway).
                damper_body: v(-1.170, 0.210, 0.520),
                damper_node: "DT".into(),
                // Axle beam with the differential (offset 0.15 m to the left, as read off
                // the cutaway), drums, hubs, wheels and tyres, half the leaves and dampers
                // (estimate).
                mass: 68.0,
                cg: v(xr, 0.268, -0.035),
                inertia: v(20.0, 20.5, 1.5),
            }),
            static_camber_deg: 0.0,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        // Strut: coil spring (rate from its dimensions, `coil_rate`: about 20.1 kN/m; the
        // secondary source gives 18.5-21 N/mm) and damper (secondary source's estimate,
        // unverified: 900 bump / 1800 rebound N s/m, at the wheel about 0.22 / 0.44 of
        // critical with this corner's mass and ride rate; the hardware test prints them).
        front_coilover: CoilOver {
            rate: coil_rate(COIL_WIRE, COIL_OUTSIDE, COIL_ACTIVE),
            bump_damping: 900.0,
            rebound_damping: 1_800.0,
            bump_gap: 0.060,
            bump_rate: 100_000.0,
            droop_gap: 0.080,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // Rear: the separate dampers (secondary source's estimate, unverified: 1100 bump /
        // 2200 rebound N s/m, about 0.31 / 0.61 of critical: the light, stiffly sprung rear
        // corner makes them relatively stronger) and the axle's bump and droop stops (the leaf rate is in the
        // axle; `rate` is unused).
        rear_coilover: CoilOver {
            rate: 0.0,
            bump_damping: 1_100.0,
            rebound_damping: 2_200.0,
            bump_gap: 0.070,
            bump_rate: 100_000.0,
            droop_gap: 0.090,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // No anti-roll bar front or rear (secondary source).
        front_arb: 0.0,
        rear_arb: 0.0,
        tyre_front,
        tyre_rear,
        // 145/80 R13: section height 116 mm, the carcass bottoms at about 85 % of it.
        rim: Rim { bottoming: 0.099, k: 1.0e6, c: 3.0e3, mu: 0.5, max: 40.0e3 },
        engine: engine(),
        drive: DriveLayout {
            // Transverse engine: the gearbox and the final drive are one spur stage each,
            // so the crank turns the same way as the wheels (about −Z).
            crank_axis: -Vector3::z(),
            engine_mounts: ["EM_r", "EM_l", "AR_r", "AR_l"].map(String::from).to_vec(),
            driven_axle: 0,
            // Final drive in the gearbox casing: it reacts on the engine mounts.
            drive: FinalDrive { diff: DiffKind::Open, mount: DiffMount::Body(["EM_r", "EM_l", "AR_r", "AR_l"].map(String::from).to_vec()) },
            transfer: Some(Transfer {
                drive: FinalDrive { diff: DiffKind::Open, mount: DiffMount::Axle },
                ratio: 1.0,
                final_drive: 5.455,
                input_axis: -Vector3::x(),
                // Three-piece shaft (about 0.003 kg m² at shaft speed) × 5.455² plus pinion,
                // crown wheel and carrier (estimate).
                shaft_inertia: 0.10,
                freewheel_hubs: false,
                engaged: false,
            }),
        },
        driveline: driveline(),
        brakes: brakes(),
        aero: Aero {
            rho: 1.225,
            cda: 0.42 * 1.80,
            cla_front: 0.05,
            cla_rear: 0.10,
            centre_of_pressure: v(0.10, 0.60, 0.0),
        },
        // Rack travel set by the period turning circle, 9.7 m (full lock about 28 deg on
        // the outer wheel; the near-parallel geometry gives the inner one about 1.5 deg
        // more). 3.5 turns lock to lock (assumed). Arms behind the axle: the rack moves
        // left for a right turn (negative).
        steering: Steering { rack_travel: 0.0585, rack_per_rad: -2.0 * 0.0585 / (3.5 * std::f64::consts::TAU), tau: 0.03 },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Engine: 965 cc pushrod four, about 35.5 kW (48 CV) at 5500-5600 rpm.
pub fn engine() -> EngineParams {
    EngineParams {
        id: "0.97",
        name: "965 cc / 48 CV",
        // Full-load torque [Nm]. 2000-5700 rpm from the factory chart (torque and power
        // curves read together; see CHART_*); outside that range extrapolated (marked).
        wot: vec![
            (0.0, 30.0),    // extrapolated
            (500.0, 40.0),  // extrapolated
            (1000.0, 50.0), // extrapolated
            (1500.0, 57.0), // extrapolated
            (2000.0, 62.5),
            (2500.0, 66.0),
            (3000.0, 68.0),
            (3500.0, 69.0),
            (4000.0, 68.5),
            (4500.0, 67.0),
            (5000.0, 64.5),
            (5500.0, 61.5),
            (5700.0, 59.0),
            (6000.0, 54.0), // extrapolated
            (6500.0, 45.0), // extrapolated
            (7000.0, 35.0), // extrapolated
        ],
        // The roadster's closed-throttle friction and pumping scaled by displacement
        // (same motoring mean effective pressure): about 2 bar at 5700 rpm (estimate).
        friction: [5.8, 0.012, 1.0e-5],
        // Crank, flywheel and clutch (assumed).
        inertia: 0.07,
        idle_rpm: 850.0,
        idle_base: 0.15,
        idle_gain: 0.6,
        idle_max: 0.40,
        // No red line found: fuel cut at 6000 rpm (assumed; the chart ends at 5700).
        limiter_rpm: 6000.0,
        limiter_band: 100.0,
        manifold_tau: 0.05,
        throttle_flow_k: 0.5,
        // In-line four (pushrod, transverse), even firing every 180 deg.
        cylinders: 4,
        firing_deg: &crate::engine::FIRING_I4,
    }
}

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        // Secondary source (unverified), agreeing with the forum's first four; fifth 0.780.
        ratios: vec![3.909, 2.056, 1.344, 0.978, 0.780],
        reverse: 3.7,
        final_drive: 5.455,
        // All gears indirect (transverse two-shaft box).
        efficiency_indirect: 0.92,
        efficiency_direct: 0.92,
        direct_gear: None,
        spin_loss: 0.03,
        clutch_capacity: 120.0,
        auto_clutch: true,
        launch_bite_rpm: 1200.0,
        launch_full_rpm: 2600.0,
        drive_lo_rpm: 900.0,
        drive_hi_rpm: 1300.0,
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
        // Steel 4.5J × 13 wheel and 145/80 R13 tyre, hub, disc or drum, half shaft
        // (estimate).
        wheel_inertia_front: 0.45,
        wheel_inertia_rear: 0.42,
        crash_box: None,
    }
}

/// Brake hardware (secondary source, unverified): front solid discs 227 × 10.8 mm with
/// single-piston floating calipers, 48 mm piston; rear drums 185 × 35 mm. The rest is
/// assumed and flagged.
pub mod brake_hw {
    /// Pedal force at full pedal [N]: a hard stop, unassisted (assumed).
    pub const PEDAL_FORCE: f64 = 500.0;
    /// Pedal lever ratio (assumed).
    pub const PEDAL_RATIO: f64 = 4.0;
    /// Master cylinder bore [m]: 3/4 in (assumed).
    pub const MASTER_BORE: f64 = 0.01905;
    /// Front caliper piston [m] (secondary source).
    pub const FRONT_PISTON: f64 = 0.048;
    /// Disc outer radius [m] (227 mm disc) and pad radial height (assumed, 40 mm): the
    /// pad's centre radius is the effective radius.
    pub const DISC_RADIUS: f64 = 0.1135;
    pub const PAD_HEIGHT: f64 = 0.040;
    /// Pad and lining friction coefficient (assumed, a usual organic lining).
    pub const MU_LINING: f64 = 0.38;
    /// Rear wheel cylinder bore [m]: 11/16 in (assumed).
    pub const WHEEL_CYLINDER: f64 = 0.01746;
    /// Drum radius [m] (185 mm drum).
    pub const DRUM_RADIUS: f64 = 0.0925;
    /// Brake factor of a leading-trailing shoe drum at mu 0.38 (drum torque over shoe
    /// actuating force times drum radius), about 2.0 (assumed; textbook value).
    pub const SHOE_FACTOR: f64 = 2.0;

    fn area(d: f64) -> f64 {
        std::f64::consts::PI / 4.0 * d * d
    }
    /// Line pressure at full pedal [Pa] (no booster, one pressure front and rear).
    pub fn line_pressure() -> f64 {
        PEDAL_FORCE * PEDAL_RATIO / area(MASTER_BORE)
    }
    /// Front brake torque per wheel at full pedal [Nm]: two pad faces of a floating
    /// caliper, 2 mu p A r.
    pub fn front_torque() -> f64 {
        2.0 * MU_LINING * line_pressure() * area(FRONT_PISTON) * (DISC_RADIUS - PAD_HEIGHT / 2.0)
    }
    /// Rear brake torque per wheel at full pedal [Nm]: shoe factor × p A × drum radius.
    pub fn rear_torque() -> f64 {
        SHOE_FACTOR * line_pressure() * area(WHEEL_CYLINDER) * DRUM_RADIUS
    }
}

pub fn brakes() -> BrakeParams {
    // Unassisted, no ABS, full pedal = the pedal force in `brake_hw`: about 900 Nm front,
    // 310 Nm rear per wheel. The model scales both with the pedal: the rear is a fixed
    // proportion of the front (no pressure limiting valve modelled). Handbrake on the
    // rear drums by lever and cables (`handbrake_hw`, an estimated linkage): about
    // 707 Nm per wheel.
    BrakeParams {
        front_max: brake_hw::front_torque(),
        rear_max: brake_hw::rear_torque(),
        handbrake_max: crate::driveline::handbrake_hw::drum_torque(brake_hw::SHOE_FACTOR, brake_hw::DRUM_RADIUS),
        handbrake_axle: 1,
    }
}

/// Period road-pattern radial, 145/80 R13 on 4.5J rims, with the radial rate `k_radial`.
/// No measured force data was found for this size (a published drum test of a 155 R13 of
/// the time exists, on a steel drum its authors call unrepresentative of the road; its
/// figures were not readable here). The values are estimates for a narrow, high-profile,
/// steel-belted radial of the period:
/// - cornering coefficient 0.20 per degree at the nominal load (2400 N, 480 N/deg):
///   period radials sit about 0.17-0.23 per degree, above bias-ply tyres (about
///   0.12-0.16) and below modern low-profile tyres (0.25-0.35); a narrow 80-series
///   radial is at the middle of the radial range. The load dependence (ky2 1.7) makes
///   the stiffness level off just above the tyre's rated load, about 1.5 times nominal;
/// - peak friction about 1.0 on dry tarmac, falling 15 % per unit load above nominal;
/// - the curve's shape from the usual Magic Formula ranges for passenger tyres: shape
///   factor 1.40 (the sliding force at 90 degrees about 0.84 of the peak) and curvature
///   -1.0 (the force keeps close to the linear slope longer and rounds over late). With
///   that slope and friction the lateral peak falls at about 10.7 degrees at the nominal
///   load (9.3 at half, 16 at twice the load), inside the 8-12 degrees usual for
///   radials of the period;
/// - longitudinal slip stiffness 18 per unit slip of load (passenger tyres about 15-25),
///   same shape factor and curvature: peak at about 12.5 % slip, 0.84 of the peak at
///   full lock;
/// - relaxation lengths at the nominal load about 0.55 m lateral (cornering stiffness /
///   carcass_ky, about twice the radius) and 0.22 m longitudinal; rolling resistance
///   coefficient 0.013 (passenger radials 0.010-0.013).
pub fn road_tyre(k_radial: f64) -> TyreParams {
    TyreParams {
        radius: TYRE_RADIUS,
        k_radial,
        c_radial: 200.0,
        fz0: 2400.0,
        cx: 1.40,
        mux: 1.05,
        mux_load: -0.15,
        ex: -1.0,
        kx: 18.0,
        kx_load: -0.10,
        cy: 1.40,
        muy: 1.00,
        muy_load: -0.15,
        ey: -1.0,
        // Cornering stiffness ky1 fz0 sin(2 atan(fz / (ky2 fz0))): 0.20 fz0 per degree
        // at fz0.
        ky1: 0.20f64.to_degrees() / (2.0 * (1.0f64 / 1.7).atan()).sin(),
        ky2: 1.7,
        camber_thrust: 0.70,
        muy_camber: 3.0,
        rbx1: 13.0,
        rbx2: 9.0,
        rcx1: 1.0,
        rby1: 7.5,
        rby2: 9.0,
        rcy1: 1.0,
        trail0: 0.025,
        trail_b: 7.0,
        rolling_resistance: 0.013,
        carcass_kx: 200e3,
        carcass_ky: 50e3,
        carcass_dx: 1000.0,
        carcass_dy: 450.0,
        v_low: 0.01,
        width: 0.115,
        // Rib-and-groove road pattern, about 30 % void (passenger road tyres 25-35 %;
        // estimate): narrow grooves, in which soil shears soil on soil; the ribs slide
        // rubber on soil.
        tread_soil: 0.30,
    }
}

/// Period M+S (mud and snow) 145 R13 with a block tread, on tarmac, with the radial rate
/// `k_radial`. Derived from the road tyre with the changes typical of block-tread M+S
/// tyres against road tyres of the same size in published comparisons (ranges, not a
/// measurement of this tyre; assumed):
/// - peak friction on dry tarmac about 12 % lower (less rubber in contact, block
///   squirm): 0.92 longitudinal, 0.88 lateral (typical 10-15 %);
/// - cornering stiffness about 20 % lower and longitudinal slip stiffness about 25 %
///   lower (the tread blocks' bending compliance in series with the carcass): a
///   cornering coefficient of 0.16 per degree and 13.5 per unit slip of load (typical
///   15-30 %);
/// - a later, flatter peak and a gentler fall-off, following from the above with the
///   road tyre's curvature: the lower stiffness against the peak force and a lower
///   shape factor (1.35 against 1.40) put the lateral peak at about 12.4 degrees (1.16
///   times the road tyre's) and the longitudinal one at about 15.4 % slip (1.23 times),
///   and keep more of the peak when sliding (0.88 of it at 90 degrees, road 0.84);
/// - the tread's lateral and longitudinal compliance lowers the contact patch's
///   stiffness to the rim more than the slip stiffness: relaxation lengths 0.65 m lateral
///   (road 0.55) and 0.23 m longitudinal (road 0.22);
/// - rolling resistance 0.016 (road 0.013; block treads typically 15-30 % higher from
///   tread-block hysteresis);
/// - on soil a larger tread factor (see `tread_soil` below);
/// - the same vertical rate: at the same inflation pressure the carcass and the air set
///   it; the deeper tread adds a few per cent of series compliance at most, inside the
///   uncertainty of the derived rate, so it is not changed.
pub fn mud_and_snow_tyre(k_radial: f64) -> TyreParams {
    let road = road_tyre(k_radial);
    TyreParams {
        cx: 1.35,
        mux: 0.92,
        kx: 13.5,
        cy: 1.35,
        muy: 0.88,
        // 0.16 fz0 per degree at fz0.
        ky1: 0.16f64.to_degrees() / (2.0 * (1.0f64 / 1.7).atan()).sin(),
        rolling_resistance: 0.016,
        carcass_kx: 140e3,
        carcass_ky: 34e3,
        // On soil: an open block pattern with wide, deep voids (about 40 % void against
        // the road tyre's 30 %) whose blocks dig in, so the soil shears soil on soil
        // over the voids and along the block tips over most of the width; taken as 0.6
        // of the contact (estimate, between the void ratio and a fully lugged tyre's
        // 1.0, where the shear surface runs at the lug tips; no measurement found).
        tread_soil: 0.60,
        ..road
    }
}

/// Sections of the equivalent beam frame. Main: the closed box members (sills, front
/// rails, floor and rear rails, cross members) as an equivalent square tube; secondary:
/// pillars, roof rails, aprons and arches as an equivalent round tube; panels: the
/// floor, roof, bulkhead, aprons, arches and rear quarters as equivalent steel shear
/// panels. The sections are calibrated to the torsional stiffness in the header (about
/// 5500 Nm/deg between the strut tops and the rear spring and damper mounts); they are
/// equivalents, not the drawn sheet-metal profiles, so they carry less than the shell's
/// mass: the rest is lumped at the nodes (see `frame`).
pub fn frame_params() -> FrameParams {
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.050,
        main_wall: 0.0009,
        secondary_size: 0.034,
        secondary_wall: 0.0007,
        panel_thickness: 0.00018,
    }
}

/// Unibody, twist reference nodes and body contact points.
pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["ST".into(), "DT".into()],
        contact: BodyContact {
            // Underbody: sills, front crossmember and rails, floor, rear rails and the
            // sump (5 mm below the lower arm's front pivots: the lowest sprung point, 180
            // mm off the ground); upper body: roof, pillars, strut towers, arches, on
            // which a car on its side or roof rests.
            points: [
                ("FB", 0.0), ("AF", -0.005), ("BB", 0.0), ("SB", 0.0), ("SR", 0.0), ("LE", 0.0), ("LS", 0.0), ("RB", 0.0),
                ("FT", 0.0), ("ST", 0.0), ("BT", 0.0), ("AP", 0.0), ("BP", 0.0), ("CP", 0.0), ("RT", 0.0), ("WA", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
            .to_vec(),
            // Outer skin where it stands out past the frame (measured from our mesh,
            // `vehicles::build_driven` on the physics' wheel centres at rest: over 3000
            // directions the skin vertex furthest past these points and the tyres, taken
            // in turn, the door mirrors' heads left out as they fold): the front wing's
            // top front corner (23.5 cm past before), the front corner low (14.6), the
            // rear quarter's top rear corner (10.4), the front panel (8.0). Furthest left:
            // 7.2 cm (the rear arch's lower edge); the mirror base 6.1 cm.
            skin: [
                ("FT", [0.032, 0.058, 0.230]),
                ("FB", [0.033, -0.016, 0.187]),
                ("RT", [-0.045, -0.460, 0.123]),
                ("FB", [0.125, 0.192, -0.190]),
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

/// The unibody as a coarse equivalent beam frame with its lumped masses.
pub fn frame() -> FrameDef {
    use TubeKind::{Main as M, Secondary as S};
    let mut f = FrameDef::default();
    f.torsion_nodes = Some(("ST".into(), ["DT".into(), "LS".into()]));
    // ---- Nodes (right side; mirrored; z = 0 a centre node) -------------------------
    // Front end.
    f.node("FB", 1.600, 0.300, 0.450); // front crossmember / bumper mount
    f.node("FT", 1.600, 0.700, 0.450); // front panel top
    f.node("RL", 1.085, 0.300, 0.420); // front rail under the strut tower
    f.node("ST", STRUT_TOP.x, STRUT_TOP.y, STRUT_TOP.z); // strut top mount
    f.node("AF", 1.190, 0.185, 0.280); // lower arm front pivot
    f.node("AR", 0.930, 0.190, 0.300); // lower arm rear pivot (crossmember)
    f.node("RK", 0.950, 0.300, 0.180); // steering rack mount
    f.node("EM", 1.200, 0.520, 0.400); // engine / gearbox mount on the rail
    // Bulkhead and A pillars.
    f.node("BB", 0.700, 0.220, 0.700); // sill front
    f.node("BT", 0.700, 0.850, 0.640); // scuttle
    f.node("TF", 0.700, 0.220, 0.0); // floor front centre
    f.node("SC", 0.700, 0.850, 0.0); // scuttle centre
    f.node("AP", 0.250, 1.400, 0.600); // A pillar top
    f.node("RF", 0.250, 1.461, 0.0); // roof front centre
    // B pillar, rear quarter.
    f.node("AM", 0.700, 0.600, 0.670); // hinge pillar at the door hinges
    f.node("SB", -0.250, 0.220, 0.700); // sill at the B pillar
    f.node("BM", -0.250, 0.850, 0.660); // B pillar at the waist (door lock)
    f.node("BP", -0.250, 1.430, 0.620); // B pillar top
    f.node("RM", -0.250, 1.461, 0.0);
    f.node("TM", -0.250, 0.220, 0.0); // floor centre under the seats
    f.node("SR", -0.650, 0.250, 0.680); // sill end, arch front
    f.node("WU", -0.650, 0.240, 0.0); // rear floor crossmember centre
    f.node("LE", -0.7275, 0.360, 0.500); // leaf front eye hanger (715 mm leaf)
    f.node("WA", -1.050, 0.700, 0.620); // rear arch top
    f.node("CP", -1.050, 1.420, 0.600); // C pillar top
    f.node("RR", -1.050, 1.461, 0.0);
    f.node("DT", -1.300, 0.620, 0.470); // rear damper top
    f.node("LS", -1.4425, 0.400, 0.500); // shackle hanger
    f.node("RC", -1.4425, 0.400, 0.0); // rear crossmember centre
    f.node("RB", -1.680, 0.380, 0.620); // rear panel bottom
    f.node("RT", -1.600, 1.380, 0.580); // tailgate header
    f.node("RE", -1.600, 1.400, 0.0);

    // ---- Members ---------------------------------------------------------------------
    // Front end: rails, aprons and the front panel are closed or double-skinned boxes
    // (main sections), carrying the engine and the strut towers.
    f.tube("FB", "FT", M);
    f.cross("FB", "FB", M);
    f.cross("FT", "FT", S);
    f.tube("FB", "RL", M);
    f.tube("FT", "ST", M);
    f.tube("FT", "EM", M);
    f.tube("RL", "ST", M);
    f.tube("RL", "EM", M);
    f.tube("EM", "ST", M);
    f.tube("RL", "AF", S);
    f.tube("AF", "AR", M);
    f.tube("FB", "AF", S);
    f.cross("AF", "AF", M);
    f.cross("AR", "AR", M);
    f.tube("RL", "AR", S);
    f.tube("RK", "AR", S);
    f.cross("RK", "RK", S);
    f.tube("RL", "BB", M);
    f.tube("AR", "BB", M);
    f.tube("ST", "BT", S);
    f.tube("EM", "BT", S);
    // Bulkhead, scuttle, A pillars, windscreen frame.
    f.tube("BB", "AM", S);
    f.tube("AM", "BT", S);
    f.tube("BT", "SC", S);
    f.tube("BB", "TF", M);
    f.tube("TF", "SC", S);
    f.tube("RK", "BT", S);
    f.tube("BT", "AP", M); // A pillar (closed box)
    f.tube("AP", "RF", S);
    // Roof.
    f.tube("AP", "BP", S);
    f.tube("BP", "RM", S);
    f.tube("RF", "RM", S);
    f.tube("BP", "CP", S);
    f.tube("CP", "RR", S);
    f.tube("RM", "RR", S);
    f.tube("CP", "RT", S);
    f.tube("RT", "RE", S);
    f.tube("RR", "RE", S);
    // Sills, floor, B pillars.
    f.tube("BB", "SB", M);
    f.tube("SB", "SR", M);
    f.tube("SB", "BM", M); // B pillar (closed box)
    f.tube("BM", "BP", M);
    f.tube("TF", "TM", M);
    f.tube("TM", "WU", M);
    f.tube("SB", "TM", M);
    f.tube("SR", "WU", M);
    // Rear: arches, rails, quarters, tailgate opening.
    f.tube("SR", "LE", M);
    f.tube("LE", "WU", S);
    f.tube("SR", "WA", S);
    f.tube("LE", "WA", S);
    f.tube("WA", "CP", M); // C pillar (closed box)
    f.tube("WA", "DT", S);
    f.tube("LE", "DT", S);
    f.tube("LE", "LS", M);
    f.tube("DT", "LS", S);
    f.tube("DT", "RB", S);
    f.tube("LS", "RB", M);
    f.tube("LS", "RC", M);
    f.tube("RB", "RT", S);
    f.tube("WA", "RT", S);
    f.cross("RB", "RB", M);
    f.cross("WA", "WA", S);
    f.cross("DT", "DT", S);

    // ---- Steel panels (shear) ----------------------------------------------------------
    f.panel(["BB", "SB", "TM", "TF"]); // front floor
    f.panel(["SB", "SR", "WU", "TM"]); // rear floor
    f.panel(["LE", "LS", "RC", "WU"]); // boot floor
    f.panel(["BB", "BT", "SC", "TF"]); // bulkhead
    f.panel(["RL", "ST", "BT", "BB"]); // inner wing / apron
    f.panel(["FB", "FT", "ST", "RL"]); // front apron
    f.panel(["AP", "BP", "RM", "RF"]); // roof front
    f.panel(["BP", "CP", "RR", "RM"]); // roof middle
    f.panel(["CP", "RT", "RE", "RR"]); // roof rear
    f.panel(["SR", "WA", "CP", "BP"]); // rear quarter
    f.panel(["LE", "DT", "WA", "SR"]); // rear arch
    f.panel(["LS", "RB", "RT", "DT"]); // rear corner

    // ---- Lumped masses (kg; estimate) --------------------------------------------------
    // Engine, gearbox with final drive and the rear drive take-off (115 kg): transverse,
    // the gearbox on the left; its mass centre about 0.41 m off the ground (near the
    // crank, estimate), split between the mounts on the rails and the subframe.
    f.mass_at("EM_r", 38.0, "engine");
    f.mass_at("EM_l", 36.0, "gearbox, take-off");
    f.mass_sym("AF", 17.0, "engine block, sump");
    f.mass_sym("AR", 24.0, "engine, gearbox (lower)");
    f.mass_sym("FB", 10.0, "radiator, fan, coolant");
    f.mass_at("FT_l", 12.0, "battery");
    f.mass_sym("ST", 11.0, "spare wheel (engine bay)");
    f.mass_sym("FB", 6.0, "front bumper");
    f.mass_sym("FT", 9.0, "bonnet, lights");
    f.mass_sym("RT", 8.0, "tailgate");
    f.mass_sym("RB", 10.0, "tailgate glass, rear bumper, lights");
    // Doors (18 kg each with glass) hang on their hinges and lock.
    for (n, kg) in [("BB", 4.0), ("SB", 4.0), ("AM", 14.0), ("BM", 14.0)] {
        f.mass_sym(n, kg, "doors and their glass");
    }
    f.mass_sym("BT", 10.0, "windscreen, wipers");
    f.mass_sym("BP", 6.0, "side glass");
    f.mass_sym("SC", 14.0, "dashboard, heater, instruments");
    f.mass_sym("RK", 7.0, "steering column and rack");
    // Masses that sit above the floor are split between the floor nodes under them and
    // the pillar nodes at the waist (0.60-0.85 m) or the rear arch top (0.70 m), so that
    // their mass centre is at its height. (The pillar tops are avoided: mass there lowers
    // the greenhouse's sway mode, where a seat actually loads the floor.)
    // Front seats (12 kg each), mass centre 0.42 m (estimate).
    f.mass_sym("SB", 8.0, "front seats");
    f.mass_sym("TM", 8.0, "front seats");
    f.mass_sym("BM", 8.0, "front seats");
    // Rear bench (12 kg), mass centre 0.40 m (estimate).
    f.mass_sym("SR", 4.0, "rear bench");
    f.mass_sym("WU", 4.0, "rear bench");
    f.mass_sym("WA", 4.0, "rear bench");
    // Driver (75 kg) on the left: mass centre about 0.57 m off the ground (seat H-point
    // about 0.25 m above the floor, the body's mass centre 0.10 m above the H-point with
    // the legs forward; estimate), about 0.35 m left of the centreline, 0.1 m behind
    // mid-wheelbase.
    for (n, kg) in [("SB_l", 10.0), ("TM", 18.0), ("TF", 2.0), ("BM_l", 35.0), ("AM_l", 10.0)] {
        f.mass_at(n, kg, "driver");
    }
    // Fuel: 35 l (26 kg) in the tank ahead of the rear axle, plus the empty tank.
    f.mass_sym("SR", 9.0, "fuel tank");
    f.mass_sym("LE", 12.0, "fuel tank");
    f.mass_at("WU", 11.0, "fuel tank");
    // Propeller shaft between its two centre bearings (sprung part) and gear lever.
    f.mass_at("TF", 3.0, "propeller shaft, front bearing");
    f.mass_at("TM", 3.0, "propeller shaft, centre bearing");
    f.mass_at("WU", 3.0, "propeller shaft, rear bearing");
    f.mass_sym("TM", 6.0, "exhaust (middle)");
    f.mass_sym("LS", 6.0, "exhaust silencer");
    // The rest of the body shell (outer skins, wings, flanges and reinforcements, sealer
    // and paint) whose stiffness is in the equivalent sections but whose mass is not:
    // set so that the car's mass is the kerb mass plus the driver (calibration item).
    for (n, kg) in [
        ("FB", 7.0), ("FT", 8.0), ("RL", 10.0), ("ST", 7.0), ("BB", 12.0), ("BT", 12.0), ("SB", 10.0), ("SR", 10.0),
        ("TM", 8.0), ("TF", 8.0), ("AP", 6.0), ("BP", 6.0), ("CP", 7.0), ("RT", 6.0), ("RM", 6.0), ("LE", 7.0),
        ("WA", 7.0), ("DT", 5.0), ("LS", 5.0), ("RB", 5.0),
    ] {
        f.mass_sym(n, kg, "body shell (non-structural share)");
    }
    f.mass_sym("TF", 6.0, "exhaust front pipe, pedals");
    // Trim, carpets, sealer and paint, wiring.
    for (n, kg) in [("BB", 4.0), ("SB", 4.0), ("SR", 4.0), ("TM", 4.0), ("WU", 4.0), ("BT", 4.0), ("AP", 3.0), ("BP", 3.0), ("CP", 3.0), ("WA", 4.0), ("LE", 4.0), ("RB", 3.0)] {
        f.mass_sym(n, kg, "trim, carpets, sealer, wiring");
    }
    f
}
