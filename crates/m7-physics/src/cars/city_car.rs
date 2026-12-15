//! The city car: a small, rounded, rear-engined two-door saloon of the 1960s (the later,
//! 1965-72 version). Steel unibody with a roll-back fabric roof; an air-cooled 499.5 cc
//! vertical twin behind the rear axle, a four-speed gearbox without synchromesh (dog
//! engagement) and the final drive with an open differential in one casing ahead of the
//! engine (a transaxle bolted to the body); rear drive through half shafts with joints.
//! Front: a transverse leaf spring that is also the lower locating member of both wheels,
//! upper wishbones, kingpin carriers, telescopic dampers. Rear: semi-trailing arms with
//! coil springs and separate dampers. Drums on all four wheels, worm-type steering box,
//! fuel tank and spare wheel in the front compartment, battery in the engine bay.
//!
//! # Measurements and where they come from
//!
//! Source kinds: **database** = a published specification database or encyclopaedia
//! entry (period factory figures as listed there); **parts** = a parts supplier's
//! catalogue entry; **listing** = a sale or auction listing quoting the factory figures
//! (weak); **review** = a later magazine review of a period car (weak for numbers);
//! **forum** = an enthusiasts' forum quoting a period road test (weak); **owner** = the
//! owner's recollection, not checked against a published source; **derived** = computed
//! here from other figures (the formula is at the value); **estimate** = estimated from
//! geometry, component masses or physics; **assumed** = no source found, a typical value
//! for the kind of part, flagged.
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, width, height | 2970, 1320, 1325 mm | database (owner agrees) |
//! | wheelbase | 1840 mm | database, owner |
//! | track front / rear | 1121 / 1135 mm | database |
//! | ground clearance | 130 mm | database |
//! | tyres | 125 R 12 (radial, SR); cross-ply of the same size as the alternative | database (125-12), owner (SR) |
//! | tyre pressures | 1.2 bar front, 1.8 bar rear | assumed (no figure found; the rear higher for the rear-heavy load) |
//! | tyre radial rate | 71 kN/m front, 106 kN/m rear | derived (the hatchback's 145 R13 rate scaled by pressure and √(width × diameter)) |
//! | kerb mass | 500 kg (taken without driver) | owner; databases list 470-520 kg |
//! | weight distribution | from the component masses below | estimate (no published figure found) |
//! | engine | 499.5 cc twin (67.4 × 70 mm), 18 CV DIN (13.2 kW) at 4600 rpm | database, listing; bore and stroke owner, consistent with the displacement |
//! | peak torque | 31 Nm at 3500 rpm | database (31 Nm, no speed given); the speed assumed |
//! | torque curve between the peaks | smooth estimate through the two published points | estimate |
//! | crank, firing | 360 deg crank (both pistons rise together), one firing per revolution | owner, general knowledge of this engine type |
//! | gear ratios 1-4 | 3.700, 2.067, 1.300, 0.875; reverse 5.14 | owner (no published table found) |
//! | final drive | 5.125 (8/41) | parts |
//! | gearbox | four speeds, no synchromesh (double declutching on every change) | database, review |
//! | top speed | 95 km/h | database, listing |
//! | 0-80 km/h | 28.6 s (unclear whether measured) | database; a forum's period road test of the earlier car: 0-50 mph in 31 s |
//! | turning circle | 8.6 m | database |
//! | steering | worm-type box (the database says worm and roller), 2.5 turns lock to lock | database, turns assumed |
//! | drums | 170 mm diameter all round; wheel cylinders 3/4 in front, 5/8 in rear | owner (diameter), assumed (cylinders) |
//! | front leaf | 3 leaves 45 × 4.5 mm, mounts 400 mm apart | assumed (sized for a usual static stress, see `LEAF_*`) |
//! | rear coil | 11 mm wire, 101 mm outside, 6 active coils | assumed (no data found) |
//! | dampers | see the values | assumed |
//! | body torsional stiffness | about 3500 Nm/deg | assumed (no figure found; a small 1950s-60s unibody with an opening fabric roof) |
//! | drag | Cd 0.38 | database (encyclopaedia's list of drag coefficients, for the original car) |
//! | frontal area | 1.30 m² | estimate (1320 × 1195 mm above the ground clearance, 82 % filled) |
//! | suspension geometry | from the dimensions above and the layout | estimate |
//! | semi-trailing arm sweep | 25 deg to the transverse axis | assumed (inside the 15-30 deg of production semi-trailing arms) |
//!
//! Every coordinate below is in the chassis frame (X forward, Y up, Z right; origin on
//! the ground, mid-wheelbase, centreline); right-hand points are mirrored.

use crate::axle::{Axle, SemiTrailing, Suspension, TransverseLeaf};
use crate::driveline::{BrakeParams, CrashBox, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive};
use crate::engine::EngineParams;
use crate::fem::Material;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Wheelbase and tracks [m] (database).
pub const WHEELBASE: f64 = 1.840;
pub const TRACK_FRONT: f64 = 1.121;
pub const TRACK_REAR: f64 = 1.135;
/// Kerb mass [kg] (owner; databases 470-520) and the driver.
pub const KERB_MASS: f64 = 500.0;
pub const DRIVER_MASS: f64 = 75.0;

/// Unloaded tyre radius, 125 R 12 (82 series): (12 × 25.4 + 2 × 0.82 × 125) / 2 mm.
pub const TYRE_RADIUS: f64 = 0.2549;
/// Section width [m].
pub const TYRE_WIDTH: f64 = 0.125;
/// Inflation pressures [bar] (assumed).
pub const PRESSURE_FRONT: f64 = 1.2;
pub const PRESSURE_REAR: f64 = 1.8;
/// Radial rate of the front tyre [N/m]: the hatchback's 145/80 R13 rate (120 kN/m at 1.8
/// bar, derived there from its loaded radius) scaled by pressure and by √(section width ×
/// outside diameter), the carcass-size dependence of a radial's vertical rate (estimate).
pub fn k_radial(pressure: f64) -> f64 {
    let ref_k = crate::cars::hatchback_4x4::K_RADIAL_FRONT;
    let ref_size = 0.145 * 2.0 * crate::cars::hatchback_4x4::TYRE_RADIUS;
    let size = TYRE_WIDTH * 2.0 * TYRE_RADIUS;
    ref_k * pressure / crate::cars::hatchback_4x4::PRESSURE_FRONT * (size / ref_size).sqrt()
}

/// Young's and shear modulus of spring steel [Pa].
pub const E_SPRING_STEEL: f64 = 206.0e9;
pub const G_SPRING_STEEL: f64 = 79.3e9;

/// Front transverse leaf (assumed: no dimensions found). Mounted at two points
/// `LEAF_MOUNT` either side of the centreline on rubber-padded supports (taken as simple
/// supports: the leaf can rotate on them); the eyes carry the kingpin carriers at
/// `LOWER_JOINT`. Three leaves 45 mm wide, 4.5 mm thick: the pack that gives about 500
/// MPa of bending stress at the mounts under the static load (a usual design stress for a
/// leaf spring; the rest test prints it). Graduated leaves outboard of the mounts (equal
/// stress), the full pack between them.
pub const LEAF_MOUNT: f64 = 0.200;
pub const LEAF_WIDTH: f64 = 0.045;
pub const LEAF_COUNT: f64 = 3.0;
pub const LEAF_THICKNESS: f64 = 0.0045;
/// Leaf eye on the kingpin carrier (right side) [m].
pub const LOWER_JOINT: Vector3<f64> = Vector3::new(0.920, 0.130, 0.475);

/// Rates of a leaf on two simple supports `±c` with its eyes at `±(c + a)` [N/m]: the
/// heave rate at each eye and the coupling between the eyes (see `axle::TransverseLeaf`).
///
/// Overhang (graduated, equal stress), tip load F: δ₁ = 6 F a³ / (E n b t³). Between the
/// supports the full pack (I = n b t³ / 12) carries the moment F a: in heave a uniform
/// moment, slope at the support F a c / (E I), so δ₂ = 12 F a² c / (E n b t³); in roll an
/// S-bend, slope F a c / (3 E I), δ₂ = 4 F a² c / (E n b t³). Heave rate k_h = E n b t³ /
/// (6 a³ + 12 a² c), roll rate k_r = E n b t³ / (6 a³ + 4 a² c), coupling (k_r − k_h) / 2.
pub fn leaf_rates(n: f64, b: f64, t: f64, a: f64, c: f64) -> (f64, f64) {
    let s = E_SPRING_STEEL * n * b * t.powi(3);
    let k_h = s / (6.0 * a.powi(3) + 12.0 * a * a * c);
    let k_r = s / (6.0 * a.powi(3) + 4.0 * a * a * c);
    (k_h, 0.5 * (k_r - k_h))
}

/// Equivalent pivot of the leaf's eye path (heave), as a fraction of the way from the
/// support to the eye. The eye's path shortens by ∫ w′²/2 over the overhang: for the
/// cantilever part δ₁ (uniform section) 3 δ₁² / (5 a), for the support's rotation δ₂
/// δ₂² / (2 a), cross term δ₁ δ₂ / a. With r = δ₁ / (δ₁ + δ₂) the arc radius is
/// a / (1 + 0.2 r²) (5 a / 6 for a pure cantilever, a for a pure rotation). r from the
/// heave deflections above (uniform section for the path shape: the graduated leaves'
/// slightly different curvature is a few per cent of an already small correction).
pub fn leaf_pivot_fraction(a: f64, c: f64) -> f64 {
    let r = (6.0 * a.powi(3)) / (6.0 * a.powi(3) + 12.0 * a * a * c);
    1.0 - 1.0 / (1.0 + 0.2 * r * r)
}

/// Rear coil (assumed): 11 mm wire, 101 mm outside diameter, 6 active coils.
pub const COIL_WIRE: f64 = 0.011;
pub const COIL_OUTSIDE: f64 = 0.101;
pub const COIL_ACTIVE: f64 = 6.0;

/// Rate of a helical compression spring, G d⁴ / (8 D³ n), D the mean diameter [N/m].
pub fn coil_rate(wire: f64, outside: f64, active: f64) -> f64 {
    let d_mean = outside - wire;
    G_SPRING_STEEL * wire.powi(4) / (8.0 * d_mean.powi(3) * active)
}

/// Semi-trailing arm pivots (right side) [m]: the axis swept 25 deg to the transverse
/// axis (assumed), the outer pivot ahead of the inner one, 330 mm ahead of the wheel
/// centre measured square to the axis, at 235 mm height (estimate).
pub const ARM_INNER: Vector3<f64> = Vector3::new(-0.760, 0.235, 0.130);
pub const ARM_OUTER: Vector3<f64> = Vector3::new(-0.602, 0.235, 0.470);

/// Tie rod inner joint relative to the steering linkage node (right side) [m].
pub const TIE_ROD_INNER_OFFSET: Vector3<f64> = Vector3::new(0.0, 0.0, 0.100);

/// Published engine figures: peak power 13.2 kW (18 CV DIN) at 4600 rpm, peak torque 31
/// Nm (database; its speed, 3500 rpm, assumed).
pub const PEAK_POWER_KW: f64 = 13.24;
pub const PEAK_POWER_RPM: f64 = 4600.0;
pub const PEAK_TORQUE_NM: f64 = 31.0;
pub const PEAK_TORQUE_RPM: f64 = 3500.0;

/// Period figures used by the tests.
pub const TOP_SPEED_KMH: f64 = 95.0;
pub const TURNING_CIRCLE: f64 = 8.6;

/// A set of tyres the car can wear (both 125-12 on the steel rims). One `TyreParams` per
/// axle for dry tarmac (the rear at its higher pressure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TyreSet {
    /// 125 R 12 steel-belted radial (SR), the owner's fitment.
    Radial,
    /// A period 125-12 cross-ply (bias-ply).
    CrossPly,
}

impl TyreSet {
    pub const ALL: [TyreSet; 2] = [TyreSet::Radial, TyreSet::CrossPly];

    pub fn name(self) -> &'static str {
        match self {
            TyreSet::Radial => "125 R 12 radial",
            TyreSet::CrossPly => "125-12 cross-ply",
        }
    }

    pub fn tyres(self) -> (TyreParams, TyreParams) {
        let f = match self {
            TyreSet::Radial => radial_tyre,
            TyreSet::CrossPly => cross_ply_tyre,
        };
        (f(k_radial(PRESSURE_FRONT)), f(k_radial(PRESSURE_REAR)))
    }
}

/// The tyres the car is built with.
pub const FITTED_TYRES: TyreSet = TyreSet::Radial;

/// The city car with a 75 kg driver on its fitted tyres.
pub fn params() -> CarParams {
    params_with_tyres(FITTED_TYRES)
}

/// The city car on the given tyre set.
pub fn params_with_tyres(tyres: TyreSet) -> CarParams {
    let (tyre_front, tyre_rear) = tyres.tyres();
    let v = Vector3::new;
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    // Design wheel-centre heights: the unloaded radius less the static corner load over
    // the tyre's radial rate (front about 1.15 kN / 71 kN/m, rear about 1.67 kN / 106
    // kN/m; the rest test checks the loads).
    let wc_f = TYRE_RADIUS - 0.0162;
    let wc_r = TYRE_RADIUS - 0.0158;
    let a = LOWER_JOINT.z - LEAF_MOUNT;
    let (k_h, k_c) = leaf_rates(LEAF_COUNT, LEAF_WIDTH, LEAF_THICKNESS, a, LEAF_MOUNT);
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
            suspension: Suspension::TransverseLeaf(TransverseLeaf {
                wheel_centre: v(xf, wc_f, TRACK_FRONT / 2.0),
                lower_joint: LOWER_JOINT,
                // Kingpin from the leaf eye to the upper joint: about 7 deg inclination,
                // 4 deg caster (estimate).
                upper_ball_joint: v(0.904, 0.360, 0.447),
                // Steering arms behind the axle. The track rods' inner joints lie, in front
                // view, on the line between the leaf's equivalent pivot and the upper
                // wishbone's pivot axis, at the outer joint's fraction of the way between
                // the carrier's two joints (the usual rule for small bump steer).
                tie_rod_outer: v(0.820, 0.200, 0.448),
                clamp_node: "LC".into(),
                rail_node: "FR".into(),
                pivot_fraction: leaf_pivot_fraction(a, LEAF_MOUNT),
                link_spread: 0.10,
                upper_front_node: "UF".into(),
                upper_rear_node: "UR".into(),
                rack_node: "RK".into(),
                tie_rod_inner_offset: TIE_ROD_INNER_OFFSET,
                leaf_rate: k_h,
                leaf_coupling: k_c,
                // Assumed: multi-leaf spring, inter-leaf friction about 6 % of the load.
                interleaf_friction: 0.06,
                friction_v0: 0.01,
                damper_body: v(0.930, 0.180, 0.440),
                damper_node: "FD".into(),
                // Kingpin carrier, stub axle, hub, drum, wheel and tyre, half the leaf's
                // overhang, the upper wishbone's share, tie rod and damper (estimate).
                mass: 18.0,
                cg: v(xf, wc_f, 0.530),
                inertia: v(0.25, 0.25, 0.10),
            }),
            static_camber_deg: 0.5,
            static_toe_in_deg: 0.1,
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::SemiTrailing(SemiTrailing {
                wheel_centre: v(xr, wc_r, TRACK_REAR / 2.0),
                inner_node: "PI".into(),
                outer_node: "PO".into(),
                spring_body: v(-0.815, 0.220, 0.490),
                spring_node: "SP".into(),
                damper_body: v(-0.950, 0.190, 0.470),
                damper_node: "RD".into(),
                // Pressed-steel arm, hub and bearing, drum, wheel and tyre, the outer half
                // of the half shaft, halves of the spring and damper (estimate).
                mass: 22.0,
                cg: v(-0.870, wc_r, 0.520),
                inertia: v(0.35, 0.35, 0.15),
            }),
            static_camber_deg: 0.0,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        // Front: the leaf is the spring (its rate is in the axle); this is the damper
        // (assumed: 600 bump / 1200 rebound N s/m) and its stops.
        front_coilover: CoilOver {
            rate: 0.0,
            bump_damping: 600.0,
            rebound_damping: 1_200.0,
            bump_gap: 0.060,
            bump_rate: 60_000.0,
            droop_gap: 0.070,
            droop_rate: 200_000.0,
            perch_offset: 0.0,
        },
        // Rear: the coil's rate (from its assumed dimensions, `coil_rate`) and the
        // separate damper (assumed: 900 bump / 1800 rebound N s/m) with the stops.
        rear_coilover: CoilOver {
            rate: coil_rate(COIL_WIRE, COIL_OUTSIDE, COIL_ACTIVE),
            bump_damping: 900.0,
            rebound_damping: 1_800.0,
            bump_gap: 0.060,
            bump_rate: 80_000.0,
            droop_gap: 0.080,
            droop_rate: 250_000.0,
            perch_offset: 0.0,
        },
        // No anti-roll bar front or rear; the front leaf's two mounts couple the sides.
        front_arb: 0.0,
        rear_arb: 0.0,
        tyre_front,
        tyre_rear,
        // 125-12: section height about 102 mm, the carcass bottoms at about 85 % of it.
        rim: Rim { bottoming: 0.087, k: 1.0e6, c: 3.0e3, mu: 0.5, max: 30.0e3 },
        engine: engine(),
        drive: DriveLayout {
            // Longitudinal engine behind the axle, its timing end facing rearwards: turning
            // clockwise seen from that end (the usual sense; assumed), the crank's
            // rotation vector points forwards.
            crank_axis: Vector3::x(),
            engine_mounts: ["EM_r", "EM_l", "EC", "TX_r", "TX_l"].map(String::from).to_vec(),
            driven_axle: 1,
            // Final drive in the transaxle casing bolted to the body.
            drive: FinalDrive { diff: DiffKind::Open, mount: DiffMount::Body(["DX_r", "DX_l", "TX_r", "TX_l"].map(String::from).to_vec()) },
            transfer: None,
        },
        driveline: driveline(),
        brakes: brakes(),
        aero: Aero {
            rho: 1.225,
            cda: 0.38 * 1.30,
            // No lift data: small lift on both axles (assumed).
            cla_front: 0.04,
            cla_rear: 0.08,
            centre_of_pressure: v(0.0, 0.60, 0.0),
        },
        // Steering box with a drop arm and track rods; in the model its kinematic
        // equivalent over the small travel of the track rods' inner ends, a rack. Travel
        // set by the period turning circle, 8.6 m (see the kinematics test); 2.5 turns
        // lock to lock (assumed). Arms behind the axle: the inner ends move left for a
        // right turn (negative).
        steering: Steering { rack_travel: STEER_TRAVEL, rack_per_rad: -2.0 * STEER_TRAVEL / (2.5 * std::f64::consts::TAU), tau: 0.03 },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Travel of the track rods' inner ends at full lock [m].
pub const STEER_TRAVEL: f64 = 0.043;

/// Engine: 499.5 cc air-cooled vertical twin, overhead valves, 18 CV DIN at 4600 rpm.
pub fn engine() -> EngineParams {
    EngineParams {
        id: "0.5",
        name: "499.5 cc twin / 18 CV",
        // Full-load torque [Nm]. Two published points: 31 Nm peak (its speed, 3500 rpm,
        // assumed) and 27.5 Nm at 4600 rpm (13.24 kW peak power / speed). The curve
        // through them is an estimate: the usual shape of a small two-valve engine with a
        // small carburettor, flat around the torque peak and falling faster above the
        // power peak, placed so that power peaks at 4600 rpm.
        wot: vec![
            (0.0, 16.0),    // estimate
            (500.0, 20.0),  // estimate
            (1000.0, 24.0), // estimate
            (1500.0, 26.5), // estimate
            (2000.0, 28.5), // estimate
            (2500.0, 29.8), // estimate
            (3000.0, 30.6), // estimate
            (3500.0, 31.0), // published peak
            (4000.0, 30.0), // estimate
            (4600.0, 27.5), // published peak power
            (5000.0, 25.0), // estimate
            (5500.0, 20.5), // estimate
            (6000.0, 15.0), // estimate
        ],
        // The roadster's closed-throttle friction and pumping scaled by displacement (the
        // same motoring mean effective pressure: about 1.8 bar at 4600 rpm, a usual value
        // for a small air-cooled two-valve engine; estimate). The engine-driven cooling
        // fan's power is inside the DIN rating, so it is not added here.
        friction: [3.0, 0.00625, 5.0e-6],
        // Crank, a relatively heavy flywheel for a twin (about 5.5 kg, 240 mm) and the
        // clutch (estimate).
        inertia: 0.05,
        idle_rpm: 850.0,
        idle_base: 0.14,
        idle_gain: 0.6,
        idle_max: 0.40,
        // No limiter on the real engine and no published maximum speed: fuel cut at
        // 5300 rpm stands for the driver's limit (assumed).
        limiter_rpm: 5300.0,
        limiter_band: 100.0,
        manifold_tau: 0.05,
        throttle_flow_k: 0.5,
        // Vertical twin, 360 deg crank: both pistons rise together and the cylinders
        // fire alternately, one each crank revolution (evenly, every 360 deg).
        cylinders: 2,
        firing_deg: &FIRING_TWIN_360,
    }
}

/// Firing angles of the twin over the four-stroke cycle [deg].
pub const FIRING_TWIN_360: [f64; 2] = [0.0, 360.0];

/// The gearbox without synchromesh (see `driveline::CrashBox`; all values assumed, no
/// data found): input side 0.006 kg m² (clutch disc about 160 mm and 1 kg, input shaft,
/// layshaft cluster and the free gears referred to the input); drag 0.25 Nm plus 0.0015
/// Nm per rad/s (bearings and oil, a warm box); dogs entering 20 deg gaps over 25 ms of
/// sleeve travel: tolerance 14 rad/s (133 rpm) at the dogs; dog-face friction 0.1 at 35
/// mm radius under a 150 N push at the sleeve (about 50 N at the knob through the lever):
/// 0.53 Nm while grinding; a push lasts 0.4 s; the clutch pedal moves in 0.2 s.
pub fn crash_box() -> CrashBox {
    CrashBox {
        input_inertia: 0.006,
        input_drag: [0.25, 0.0015],
        dog_gap_deg: 20.0,
        dog_travel_time: 0.025,
        dog_mu: 0.10,
        dog_radius: 0.035,
        fork_force: 150.0,
        push_time: 0.4,
        assist: true,
        pedal_time: 0.2,
    }
}

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        // Owner's figures (no published table found).
        ratios: vec![3.700, 2.067, 1.300, 0.875],
        reverse: 5.14,
        // 8/41 crown wheel and pinion (parts catalogue).
        final_drive: 41.0 / 8.0,
        // All gears indirect (no direct drive in a transaxle); spur gears and a bevel
        // final drive (estimate).
        efficiency_indirect: 0.90,
        efficiency_direct: 0.90,
        direct_gear: None,
        spin_loss: 0.02,
        // About twice the engine's peak torque (assumed).
        clutch_capacity: 60.0,
        auto_clutch: true,
        launch_bite_rpm: 1100.0,
        launch_full_rpm: 2300.0,
        drive_lo_rpm: 800.0,
        drive_hi_rpm: 1200.0,
        sync_rpm: 100.0,
        takeup_slip_rpm: 900.0,
        lsd_preload: 0.0,
        lsd_ramp: 0.0,
        lsd_ramp_coast: 0.0,
        lsd_viscous: 0.0,
        lsd_viscous_max: 0.0,
        constraint_tau: 0.004,
        // The synchromesh timings are not used by a box without synchromesh, except the
        // clutch's take-up after an assisted change and the fuel held off after an
        // upshift until the clutch has synchronised.
        upshift_cut: 0.25,
        downshift_neutral: 0.15,
        engage_time: 0.30,
        auto_blip: true,
        upshift_sync_cut: 0.5,
        // Steel 3.5 × 12 wheel, 125-12 tyre, hub and drum; rear with the half shaft
        // (estimate).
        wheel_inertia_front: 0.30,
        wheel_inertia_rear: 0.32,
        crash_box: Some(crash_box()),
    }
}

/// Brake hardware: drums of 170 mm diameter on all four wheels (owner); the rest assumed
/// and flagged.
pub mod brake_hw {
    /// Pedal force at full pedal [N]: a hard stop, unassisted (assumed).
    pub const PEDAL_FORCE: f64 = 500.0;
    /// Pedal lever ratio (assumed).
    pub const PEDAL_RATIO: f64 = 4.5;
    /// Master cylinder bore [m]: 3/4 in (assumed).
    pub const MASTER_BORE: f64 = 0.01905;
    /// Wheel cylinder bores [m]: 3/4 in front, 5/8 in rear (assumed).
    pub const FRONT_CYLINDER: f64 = 0.01905;
    pub const REAR_CYLINDER: f64 = 0.015875;
    /// Drum radius [m].
    pub const DRUM_RADIUS: f64 = 0.085;
    /// Brake factor of a leading-trailing shoe drum at lining mu 0.38 (drum torque over
    /// shoe actuating force times drum radius), about 2.0 (textbook value; assumed).
    pub const SHOE_FACTOR: f64 = 2.0;

    fn area(d: f64) -> f64 {
        std::f64::consts::PI / 4.0 * d * d
    }
    /// Line pressure at full pedal [Pa].
    pub fn line_pressure() -> f64 {
        PEDAL_FORCE * PEDAL_RATIO / area(MASTER_BORE)
    }
    /// Brake torque per wheel at full pedal [Nm]: shoe factor × p A × drum radius.
    pub fn front_torque() -> f64 {
        SHOE_FACTOR * line_pressure() * area(FRONT_CYLINDER) * DRUM_RADIUS
    }
    pub fn rear_torque() -> f64 {
        SHOE_FACTOR * line_pressure() * area(REAR_CYLINDER) * DRUM_RADIUS
    }
}

pub fn brakes() -> BrakeParams {
    // Unassisted, no ABS, one line pressure front and rear: about 380 Nm front, 265 Nm
    // rear per wheel at a 500 N pedal. Handbrake on the rear drums, 250 Nm per wheel
    // (assumed).
    BrakeParams { front_max: brake_hw::front_torque(), rear_max: brake_hw::rear_torque(), handbrake_max: 250.0, handbrake_axle: 1 }
}

/// Period steel-belted radial, 125 R 12, with the radial rate `k_radial`. No force data
/// found for this size; the curve is the hatchback's period road radial (145/80 R13, see
/// `hatchback_4x4::road_tyre`: same construction and era, its basis stated there) at this
/// tyre's size: the same cornering coefficient (0.20 per degree at the nominal load), peak
/// friction, shape and slip stiffness per unit load; a nominal load of 2000 N (near the
/// car's mean corner load and below the size's rated load); relaxation lengths of about
/// twice the radius (0.50 m) laterally and 0.20 m longitudinally; rolling resistance
/// 0.013. Pressure's effect on the cornering stiffness is left out (assumed the same front
/// and rear).
pub fn radial_tyre(k_radial: f64) -> TyreParams {
    let base = crate::cars::hatchback_4x4::road_tyre(k_radial);
    let fz0 = 2000.0;
    let c_alpha = 0.20f64.to_degrees() * fz0;
    TyreParams {
        radius: TYRE_RADIUS,
        fz0,
        carcass_ky: c_alpha / 0.50,
        carcass_kx: base.kx * fz0 / 0.20,
        carcass_dx: 900.0,
        carcass_dy: 400.0,
        width: 0.100,
        ..base
    }
}

/// Period cross-ply (bias-ply) 125-12, with the radial rate `k_radial` (the same at the
/// same pressure: assumed). No force data found; the differences from the radial above
/// are those typical of bias-ply against radial tyres of the period, taken from the
/// middle of their usual ranges (assumed):
/// - cornering coefficient 0.14 per degree (bias-ply about 0.12-0.16, radial 0.17-0.23);
///   longitudinal slip stiffness 13 per unit slip of load (radial 18);
/// - peak friction about 5 % lower (1.00 / 0.95): the tread squirms more;
/// - with the lower stiffness, a later peak and a gentler fall-off; shape factor 1.35
///   (radial 1.40) as for the hatchback's softer M+S tyres;
/// - more camber thrust per degree (bias-ply tyres about 1.5 times a radial's);
/// - relaxation lengths 0.75 m lateral and 0.25 m longitudinal (softer tread and belt);
/// - rolling resistance 0.016 (more hysteresis in the crossed plies).
pub fn cross_ply_tyre(k_radial: f64) -> TyreParams {
    let r = radial_tyre(k_radial);
    let c_alpha = 0.14f64.to_degrees() * r.fz0;
    TyreParams {
        cx: 1.35,
        mux: 1.00,
        kx: 13.0,
        cy: 1.35,
        muy: 0.95,
        ky1: 0.14f64.to_degrees() / (2.0 * (1.0f64 / r.ky2).atan()).sin(),
        camber_thrust: 1.5 * r.camber_thrust,
        rolling_resistance: 0.016,
        carcass_ky: c_alpha / 0.75,
        carcass_kx: 13.0 * r.fz0 / 0.25,
        ..r
    }
}

/// Sections of the equivalent beam frame (main: sills, rails, crossmembers, tunnel and the
/// closed pillars as an equivalent square tube; secondary: roof frame, wing and arch
/// edges as an equivalent round tube; panels: floor, bulkhead, inner wings, arches, roof
/// edges and the engine-bay sides as steel shear panels). The roof is mostly an opening
/// fabric panel: its panels are thin. Calibrated to the assumed torsional stiffness of
/// about 3500 Nm/deg between the leaf mounts and the rear spring tops; equivalents, not
/// the drawn profiles, so they carry less than the shell's mass (the rest is lumped).
pub fn frame_params() -> FrameParams {
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.045,
        main_wall: 0.0008,
        secondary_size: 0.030,
        secondary_wall: 0.0007,
        panel_thickness: 0.00015,
    }
}

/// Unibody, twist reference nodes and body contact points.
pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["LC".into(), "SP".into()],
        contact: BodyContact {
            // Underbody: front panel, the leaf's mounts (the lowest point, 130 mm), sills,
            // rear arm pivots, the engine's sump (180 mm off the ground) and the rear
            // panel; upper body: front panel top, wings, scuttle, roof frame, engine lid.
            points: [
                ("FB", 0.0), ("LC", 0.0), ("BB", 0.0), ("SB", 0.0), ("SR", 0.0), ("PI", 0.0), ("EM", -0.22), ("RB", 0.0),
                ("FT", 0.0), ("WF", 0.0), ("BT", 0.0), ("AP", 0.0), ("BP", 0.0), ("CP", 0.0), ("EL", 0.0), ("RT", 0.0), ("WA", 0.0),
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
    f.torsion_nodes = Some(("LC".into(), ["SP".into(), "PI".into()]));
    // ---- Nodes (right side; mirrored; z = 0 a centre node) -------------------------
    // Front compartment (luggage, fuel tank, spare wheel) and front suspension.
    f.node("FB", 1.400, 0.320, 0.450); // front panel bottom / bumper mount
    f.node("FT", 1.380, 0.680, 0.450); // front panel top
    f.node("FR", 0.920, 0.300, 0.300); // front rail at the axle (crossmember end)
    f.node("LC", 0.920, LOWER_JOINT.y, LEAF_MOUNT); // leaf mount on the crossmember
    f.node("UF", 1.020, 0.335, 0.280); // upper wishbone front pivot
    f.node("UR", 0.820, 0.335, 0.280); // upper wishbone rear pivot
    f.node("FD", 0.950, 0.600, 0.400); // front damper top (inner wing)
    f.node("RK", 0.820, 0.1895, 0.130); // steering linkage (box and idler)
    f.node("WF", 0.920, 0.700, 0.550); // front wing top
    // Bulkhead and A pillars.
    f.node("BB", 0.550, 0.200, 0.620); // sill front
    f.node("BT", 0.550, 0.850, 0.600); // scuttle
    f.node("TF", 0.550, 0.180, 0.0); // floor front centre (tunnel)
    f.node("SC", 0.550, 0.850, 0.0); // scuttle centre
    f.node("AM", 0.550, 0.550, 0.630); // hinge pillar at the door hinges
    f.node("AP", 0.200, 1.250, 0.560); // A pillar top
    f.node("RF", 0.200, 1.325, 0.0); // roof front centre
    // B pillar, floor.
    f.node("SB", -0.300, 0.200, 0.640); // sill at the B pillar
    f.node("BM", -0.300, 0.800, 0.630); // B pillar at the waist (door lock)
    f.node("BP", -0.300, 1.290, 0.560); // B pillar top
    f.node("RM", -0.300, 1.325, 0.0); // roof middle centre
    f.node("TM", -0.300, 0.180, 0.0); // floor centre under the seats
    // Rear suspension and engine bay.
    f.node("SR", -0.600, 0.220, 0.620); // sill end, arch front
    f.node("XR", -0.680, 0.240, 0.0); // rear crossmember centre
    f.node("PI", ARM_INNER.x, ARM_INNER.y, ARM_INNER.z); // arm inner pivot
    f.node("PO", ARM_OUTER.x, ARM_OUTER.y, ARM_OUTER.z); // arm outer pivot
    f.node("TX", -0.700, 0.300, 0.120); // transaxle front mount
    f.node("SP", -0.815, 0.520, 0.490); // rear spring top
    f.node("RD", -0.960, 0.560, 0.450); // rear damper top
    f.node("WA", -0.920, 0.700, 0.570); // rear arch top
    f.node("DX", -0.920, 0.280, 0.180); // final drive casing mount
    f.node("CP", -0.800, 1.220, 0.520); // C pillar top
    f.node("RE", -0.800, 1.280, 0.0); // roof rear centre
    f.node("EL", -1.150, 0.800, 0.500); // engine lid front / rear window bottom
    f.node("EM", -1.250, 0.400, 0.250); // engine mount (rear crossmember)
    f.node("EC", -1.350, 0.450, 0.0); // engine rear mount centre
    f.node("RB", -1.530, 0.350, 0.500); // rear panel bottom
    f.node("RT", -1.480, 0.780, 0.480); // engine lid rear

    // ---- Members ---------------------------------------------------------------------
    // Front end: crossmember carrying the leaf, rails to the sills, inner wings.
    f.tube("FB", "FT", S);
    f.cross("FB", "FB", M);
    f.cross("FT", "FT", S);
    f.tube("FB", "FR", M);
    f.tube("FR", "LC", M);
    f.cross("LC", "LC", M);
    f.tube("FR", "UF", S);
    f.tube("FR", "UR", S);
    f.tube("UF", "UR", S);
    f.tube("UF", "FD", S);
    f.tube("UR", "FD", S);
    f.tube("FD", "WF", S);
    f.tube("FT", "WF", M);
    f.tube("FT", "FD", S);
    f.tube("WF", "BT", M);
    f.tube("FD", "BT", S);
    f.tube("FR", "BB", M);
    f.tube("LC", "BB", M);
    f.tube("RK", "UR", S);
    f.tube("RK", "LC", S);
    f.cross("RK", "RK", S);
    // Bulkhead, scuttle, A pillars, windscreen frame.
    f.tube("BB", "AM", S);
    f.tube("AM", "BT", S);
    f.tube("BT", "SC", S);
    f.tube("BB", "TF", M);
    f.tube("TF", "SC", S);
    f.tube("BT", "AP", M);
    f.tube("AP", "RF", S);
    // Roof frame (the opening is fabric).
    f.tube("AP", "BP", S);
    f.tube("BP", "RM", S);
    f.tube("RF", "RM", S);
    f.tube("BP", "CP", S);
    f.tube("CP", "RE", S);
    f.tube("RM", "RE", S);
    // Sills, floor and tunnel, B pillars.
    f.tube("BB", "SB", M);
    f.tube("SB", "SR", M);
    f.tube("SB", "BM", M);
    f.tube("BM", "BP", M);
    f.tube("TF", "TM", M);
    f.tube("TM", "XR", M);
    f.tube("SB", "TM", M);
    f.tube("SR", "XR", M);
    // Rear: arm pivots on the crossmember, arches, spring and damper towers, engine bay.
    f.tube("SR", "PO", M);
    f.tube("PO", "PI", M);
    f.tube("PI", "XR", M);
    f.tube("TX", "PI", S);
    f.tube("TX", "XR", S);
    f.cross("TX", "TX", S);
    f.tube("SR", "WA", S);
    f.tube("WA", "PO", S);
    f.tube("WA", "SP", S);
    f.tube("SP", "PO", S);
    f.tube("SP", "RD", S);
    f.tube("RD", "WA", S);
    f.tube("WA", "CP", M);
    f.tube("CP", "EL", S);
    f.tube("WA", "EL", S);
    f.tube("EL", "RD", S);
    f.tube("EL", "RT", S);
    f.tube("RD", "EM", S);
    f.tube("PO", "DX", S);
    f.tube("PI", "DX", M);
    f.tube("DX", "EM", M);
    f.tube("EM", "RB", M);
    f.tube("EM", "EC", M);
    f.tube("RB", "RT", S);
    f.cross("RB", "RB", M);
    f.cross("EL", "EL", S);
    f.cross("DX", "DX", M);
    f.cross("RD", "RD", S);

    // ---- Steel panels (shear) ----------------------------------------------------------
    f.panel(["BB", "SB", "TM", "TF"]); // front floor
    f.panel(["SB", "SR", "XR", "TM"]); // rear floor
    f.panel(["BB", "BT", "SC", "TF"]); // bulkhead
    f.panel(["FR", "WF", "BT", "BB"]); // inner wing
    f.panel(["FB", "FT", "WF", "FR"]); // front apron
    f.panel(["AP", "BP", "RM", "RF"]); // roof edge front
    f.panel(["BP", "CP", "RE", "RM"]); // roof edge rear
    f.panel(["SR", "WA", "CP", "BP"]); // rear quarter
    f.panel(["PO", "SP", "WA", "SR"]); // rear arch
    f.panel(["EM", "RB", "RT", "EL"]); // engine bay side

    // ---- Lumped masses (kg; estimate) --------------------------------------------------
    // Engine (62 kg with fan and shroud, carburettor, dynamo, flywheel and clutch) behind
    // the axle, mass centre about 0.42 m off the ground and 0.35 m behind the axle.
    f.mass_sym("EM", 40.0, "engine");
    f.mass_at("EC", 22.0, "engine");
    // Gearbox and final drive with oil (28 kg), ahead of the engine.
    f.mass_sym("TX", 12.0, "gearbox");
    f.mass_sym("DX", 16.0, "final drive");
    f.mass_sym("RB", 6.0, "exhaust silencer");
    f.mass_at("EL_r", 11.0, "battery (engine bay)");
    // Front compartment: 22 l tank with fuel (20 kg) against the bulkhead, spare wheel
    // (9 kg) in front of it.
    f.mass_sym("BB", 6.0, "fuel tank");
    f.mass_sym("BT", 6.0, "fuel tank");
    f.mass_sym("WF", 8.0, "fuel tank");
    f.mass_sym("FB", 5.0, "spare wheel");
    f.mass_sym("FT", 4.0, "spare wheel");
    f.mass_sym("FB", 3.0, "front bumper");
    f.mass_sym("RB", 3.0, "rear bumper");
    f.mass_sym("FT", 3.0, "front lights, bonnet catch");
    f.mass_sym("RT", 4.0, "engine lid, rear lights");
    // Doors (12 kg each with glass) hang on their hinges and lock.
    for (n, kg) in [("BB", 3.0), ("SB", 3.0), ("AM", 9.0), ("BM", 9.0)] {
        f.mass_sym(n, kg, "doors and their glass");
    }
    f.mass_sym("BT", 6.0, "windscreen, wiper");
    f.mass_sym("EL", 4.0, "rear window");
    f.mass_sym("SC", 8.0, "dashboard, steering column, heater ducts");
    f.mass_sym("RK", 4.0, "steering box and linkage");
    // Seats (two front seats 8 kg each, rear bench 6 kg) between the floor and the
    // waist-height pillar nodes, mass centre about 0.40 m.
    f.mass_sym("SB", 6.0, "front seats");
    f.mass_sym("TM", 6.0, "front seats");
    f.mass_sym("BM", 4.0, "front seats");
    f.mass_sym("SR", 3.0, "rear bench");
    f.mass_sym("XR", 3.0, "rear bench");
    // Driver (75 kg) on the left: mass centre about 0.50 m off the ground (a low seat on
    // a low floor), 0.27 m left of the centreline, 0.20 m behind mid-wheelbase (estimate).
    for (n, kg) in [("SB_l", 20.0), ("TM", 20.0), ("TF", 3.0), ("BM_l", 25.0), ("AM_l", 7.0)] {
        f.mass_at(n, kg, "driver");
    }
    // Rest of the body shell (outer skins, wings, flanges and reinforcements, sealer and
    // paint, the fabric roof) whose stiffness is in the equivalent sections but whose mass
    // is not: set so that the car's mass is the kerb mass plus the driver (calibration
    // item).
    for (n, kg) in [
        ("FB", 6.0), ("FT", 7.0), ("FR", 7.0), ("FD", 5.0), ("WF", 6.0), ("BB", 10.0), ("BT", 10.0), ("SB", 10.0),
        ("SR", 10.0), ("TM", 7.0), ("TF", 7.0), ("AP", 5.0), ("BP", 5.0), ("CP", 5.0), ("WA", 8.0), ("SP", 5.0),
        ("EL", 7.0), ("RT", 5.0), ("RB", 5.0), ("XR", 5.0),
    ] {
        f.mass_sym(n, kg, "body shell (non-structural share)");
    }
    // Trim, carpets, wiring.
    for (n, kg) in [("BB", 2.0), ("SB", 4.0), ("SR", 2.0), ("TM", 4.0), ("BT", 2.0), ("WA", 2.0), ("EL", 1.0)] {
        f.mass_sym(n, kg, "trim, carpets, wiring");
    }
    f
}
