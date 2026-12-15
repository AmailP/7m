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
//! quoting a manual (weak); **estimate** = estimated from geometry, component masses or
//! physics; **assumed** = no source found, a typical value for the kind of part, flagged.
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, overhangs | 3390 mm, 585 / 635 mm | sheet |
//! | wheelbase | 2170 mm | sheet |
//! | width, height | 1485 mm, 1461 mm | sheet |
//! | track front / rear | 1254 / 1258 mm | sheet |
//! | tyres | 145 R13 (145/80 R13, radius 281 mm) | sheet, database |
//! | ground clearance | about 180 mm | owner |
//! | kerb mass | 740 kg (whether with driver is ambiguous; taken without) | database, owner |
//! | engine | 965 cc, 35.5 kW at 5500-5600 rpm, 6.9 daNm at 3500 | chart, database |
//! | gear ratios 1-5 | 3.909, 2.056, 1.344, 0.978, 0.730 | forum (weak; 5th disputed 0.730/0.78) |
//! | reverse | 3.7 | assumed |
//! | final drive | 5.455 (60/11) | forum (weak) |
//! | rear final drive | 5.455, propeller shaft at gearbox-output speed | assumed (overall ratio front = rear is required by the rigid coupling) |
//! | top speed, 0-100 km/h | 134-135 km/h, 18.1 s | database |
//! | fuel tank | 35 l, ahead of the rear axle | database, cutaway |
//! | turning circle | 9.7 m | database |
//! | steering | unassisted rack, 3.5 turns lock to lock | cutaway / assumed |
//! | brakes | front discs, rear drums; torques | cutaway / estimate from wheel loads |
//! | mass distribution, CG height | from the component masses below | estimate |
//! | spring, leaf and damper rates | soft ride, about 1.3 Hz front / 1.5 Hz rear | assumed |
//! | front anti-roll bar | present, light | assumed |
//! | body torsional stiffness | about 6200 Nm/deg | assumed (no period figure found) |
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

/// Engine chart points as read off the factory chart (rpm, kW from the power curve, daNm
/// from the torque curve), for the check of the torque table. Read at the curves' centre
/// lines; the reading uncertainty is about ±0.3 kW and ±0.1 daNm.
pub const CHART_POWER_KW: [(f64, f64); 7] =
    [(2200.0, 14.7), (3000.0, 21.2), (4000.0, 29.0), (4500.0, 31.9), (5000.0, 34.2), (5500.0, 35.5), (5700.0, 35.2)];
pub const CHART_TORQUE_DANM: [(f64, f64); 6] = [(2000.0, 6.3), (3000.0, 6.9), (3500.0, 6.95), (4000.0, 6.9), (5000.0, 6.4), (5700.0, 5.8)];

/// The hatchback 4x4 with a 75 kg driver, lever out (front drive).
pub fn params() -> CarParams {
    let v = Vector3::new;
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    // Design wheel-centre height: tyre radius less a static deflection of about 15 mm
    // (2.3 kN at 150 kN/m).
    let wc_y = 0.266;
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
                wheel_centre: v(xf, wc_y, TRACK_FRONT / 2.0),
                lower_ball_joint: v(xf, 0.135, 0.575),
                // Steering arm behind the axle, rack on the bulkhead side.
                tie_rod_outer: v(0.950, 0.300, 0.560),
                lower_front_node: "AF".into(),
                lower_rear_node: "AR".into(),
                rack_node: "RK".into(),
                // Inner joint placed for least bump steer (about ±0.3 deg over ±60 mm).
                tie_rod_inner_offset: v(0.0, 0.045, 0.020),
                top_node: "ST".into(),
                // On the strut axis, 8 mm outboard of the steering axis (lower ball joint
                // to top mount): kingpin inclination about 10 deg, caster about 2.5 deg.
                strut_lower: v(1.0767, 0.330, 0.548),
                spring_seat: v(1.0694, 0.500, 0.514),
                // Assumed: PTFE-lined rod guide and piston band, mu 0.06; guide 200 mm
                // below the top mount, piston 120 mm below the guide at ride height.
                friction: StrutFriction { mu: 0.06, top_to_guide: 0.20, guide_to_piston: 0.12, v0: 0.01 },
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
                wheel_centre: v(xr, wc_y, TRACK_REAR / 2.0),
                // Overslung leaves, seats on top of the axle tube, 1.0 m eye to shackle
                // (estimate from the cutaway).
                seat: v(xr, 0.330, 0.500),
                eye_node: "LE".into(),
                shackle_node: "LS".into(),
                windup_node: "WU".into(),
                windup_drop: 0.12,
                // Assumed: about 1.5 Hz rear ride with the corner masses below.
                leaf_rate: 15_000.0,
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
        // Strut: coil spring and damper (assumed rates: about 1.3 Hz front ride, damping
        // about a quarter of critical).
        front_coilover: CoilOver {
            rate: 17_000.0,
            bump_damping: 1_300.0,
            rebound_damping: 2_600.0,
            bump_gap: 0.060,
            bump_rate: 100_000.0,
            droop_gap: 0.080,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // Rear: the separate dampers and the axle's bump and droop stops (the leaf rate is
        // in the axle; `rate` is unused).
        rear_coilover: CoilOver {
            rate: 0.0,
            bump_damping: 1_100.0,
            rebound_damping: 2_300.0,
            bump_gap: 0.070,
            bump_rate: 100_000.0,
            droop_gap: 0.090,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        front_arb: 5_000.0,
        rear_arb: 0.0,
        tyre_front: tyre(),
        tyre_rear: tyre(),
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
        steering: Steering { rack_travel: 0.058, rack_per_rad: -2.0 * 0.058 / (3.5 * std::f64::consts::TAU), tau: 0.03 },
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
    }
}

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        ratios: vec![3.909, 2.056, 1.344, 0.978, 0.730],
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
    }
}

pub fn brakes() -> BrakeParams {
    // Unassisted; full pedal locks the fronts on dry tarmac (about 880 Nm at 1 g with
    // this load transfer). The rear drums are limited by a pressure regulator (modelled
    // as a fixed lower maximum). Estimate from wheel loads.
    BrakeParams { front_max: 950.0, rear_max: 220.0, handbrake_max: 350.0, handbrake_axle: 1 }
}

/// Period narrow radial, 145/80 R13 at about 1.8 bar. No measured data was found: the
/// values are typical of a narrow high-profile radial of the time (assumed): peak
/// friction about 1.0 on dry tarmac, cornering stiffness about 12 per rad of load,
/// relaxation length about 0.6 m, softer carcass and lower radial rate than the
/// roadster's semi-slicks.
pub fn tyre() -> TyreParams {
    TyreParams {
        radius: TYRE_RADIUS,
        k_radial: 150e3,
        c_radial: 200.0,
        fz0: 2400.0,
        cx: 1.40,
        mux: 1.05,
        mux_load: -0.15,
        ex: 0.0,
        kx: 15.0,
        kx_load: -0.10,
        cy: 1.40,
        muy: 1.00,
        muy_load: -0.15,
        ey: 0.10,
        ky1: 13.7,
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
    }
}

/// Sections of the equivalent beam frame. Main: the closed box members (sills, front
/// rails, floor and rear rails, cross members) as an equivalent square tube; secondary:
/// pillars, roof rails, aprons and arches as an equivalent round tube; panels: the
/// floor, roof, bulkhead, aprons, arches and rear quarters as equivalent steel shear
/// panels. The sections are calibrated to the torsional stiffness in the header (about
/// 6200 Nm/deg between the strut tops and the rear spring and damper mounts); they are
/// equivalents, not the drawn sheet-metal profiles, so they carry less than the shell's
/// mass: the rest is lumped at the nodes (see `frame`).
pub fn frame_params() -> FrameParams {
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.055,
        main_wall: 0.0010,
        secondary_size: 0.038,
        secondary_wall: 0.0008,
        panel_thickness: 0.0003,
    }
}

/// Unibody, twist reference nodes and body contact points.
pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["ST".into(), "DT".into()],
        contact: BodyContact {
            // Underbody: sills, front crossmember and rails, floor, rear rails and the
            // sump (20 mm below the subframe pivots: the lowest sprung point, 180 mm off
            // the ground); upper body: roof, pillars, strut
            // towers, arches, on which a car on its side or roof rests.
            points: [
                ("FB", 0.0), ("AF", -0.020), ("BB", 0.0), ("SB", 0.0), ("SR", 0.0), ("LE", 0.0), ("LS", 0.0), ("RB", 0.0),
                ("FT", 0.0), ("ST", 0.0), ("BT", 0.0), ("AP", 0.0), ("BP", 0.0), ("CP", 0.0), ("RT", 0.0), ("WA", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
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
    f.node("ST", 1.060, 0.720, 0.470); // strut top mount
    f.node("AF", 1.190, 0.200, 0.280); // lower arm front pivot
    f.node("AR", 0.930, 0.205, 0.300); // lower arm rear pivot (crossmember)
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
    f.node("SB", -0.250, 0.220, 0.700); // sill at the B pillar
    f.node("BP", -0.250, 1.430, 0.620); // B pillar top
    f.node("RM", -0.250, 1.461, 0.0);
    f.node("TM", -0.250, 0.220, 0.0); // floor centre under the seats
    f.node("SR", -0.650, 0.250, 0.680); // sill end, arch front
    f.node("WU", -0.650, 0.240, 0.0); // rear floor crossmember centre
    f.node("LE", -0.585, 0.360, 0.500); // leaf front eye hanger
    f.node("WA", -1.050, 0.700, 0.620); // rear arch top
    f.node("CP", -1.050, 1.420, 0.600); // C pillar top
    f.node("RR", -1.050, 1.461, 0.0);
    f.node("DT", -1.300, 0.620, 0.470); // rear damper top
    f.node("LS", -1.585, 0.400, 0.500); // shackle hanger
    f.node("RC", -1.585, 0.400, 0.0); // rear crossmember centre
    f.node("RB", -1.680, 0.380, 0.620); // rear panel bottom
    f.node("RT", -1.600, 1.380, 0.580); // tailgate header
    f.node("RE", -1.600, 1.400, 0.0);

    // ---- Members ---------------------------------------------------------------------
    // Front end.
    f.tube("FB", "FT", S);
    f.cross("FB", "FB", M);
    f.cross("FT", "FT", S);
    f.tube("FB", "RL", M);
    f.tube("FT", "ST", S);
    f.tube("FT", "EM", S);
    f.tube("RL", "ST", S);
    f.tube("RL", "EM", S);
    f.tube("EM", "ST", S);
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
    f.tube("BB", "BT", S);
    f.tube("BT", "SC", S);
    f.tube("BB", "TF", M);
    f.tube("TF", "SC", S);
    f.tube("RK", "BT", S);
    f.tube("BT", "AP", S);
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
    f.tube("SB", "BP", S);
    f.tube("TF", "TM", M);
    f.tube("TM", "WU", M);
    f.tube("SB", "TM", M);
    f.tube("SR", "WU", M);
    // Rear: arches, rails, quarters, tailgate opening.
    f.tube("SR", "LE", M);
    f.tube("LE", "WU", S);
    f.tube("SR", "WA", S);
    f.tube("LE", "WA", S);
    f.tube("WA", "CP", S);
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
    // the gearbox on the left.
    f.mass_at("EM_r", 32.0, "engine");
    f.mass_at("EM_l", 30.0, "gearbox, take-off");
    f.mass_sym("AF", 23.0, "engine block, sump");
    f.mass_sym("AR", 30.0, "engine, gearbox (lower)");
    f.mass_sym("FB", 10.0, "radiator, fan, coolant");
    f.mass_at("FT_l", 12.0, "battery");
    f.mass_sym("ST", 11.0, "spare wheel (engine bay)");
    f.mass_sym("FB", 6.0, "front bumper");
    f.mass_sym("FT", 9.0, "bonnet, lights");
    f.mass_sym("RT", 8.0, "tailgate");
    f.mass_sym("RB", 10.0, "tailgate glass, rear bumper, lights");
    for (n, kg) in [("BB", 9.0), ("SB", 9.0), ("AP", 9.0), ("BP", 9.0)] {
        f.mass_sym(n, kg, "doors and their glass");
    }
    f.mass_sym("BT", 10.0, "windscreen, wipers");
    f.mass_sym("BP", 6.0, "side glass");
    f.mass_sym("SC", 14.0, "dashboard, heater, instruments");
    f.mass_sym("RK", 7.0, "steering column and rack");
    // Front seats (12 kg each) and the rear bench.
    f.mass_sym("SB", 12.0, "front seats");
    f.mass_sym("TM", 12.0, "front seats");
    f.mass_sym("SR", 6.0, "rear bench");
    f.mass_sym("WU", 6.0, "rear bench");
    // Driver (75 kg) on the left: seat between the left sill and the tunnel.
    for (n, kg) in [("SB_l", 22.0), ("TM", 22.0), ("BB_l", 8.0), ("BP_l", 6.0), ("AP_l", 4.0), ("TF", 6.0), ("SR_l", 7.0)] {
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
        ("FB", 7.0), ("FT", 8.0), ("RL", 8.0), ("ST", 7.0), ("BB", 10.0), ("BT", 10.0), ("SB", 8.0), ("SR", 8.0),
        ("TM", 7.0), ("TF", 7.0), ("AP", 6.0), ("BP", 6.0), ("CP", 6.0), ("RT", 6.0), ("RM", 6.0), ("LE", 6.0),
        ("WA", 6.0), ("DT", 5.0), ("LS", 5.0), ("RB", 5.0),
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
