//! Vehicle data: `CarParams::roadster()` collects every physical parameter.
//!
//! Coordinates: chassis frame, X forward, Y up, Z right, origin on the ground plane at
//! mid-wheelbase on the centreline at design ride height. Corner geometry is given for
//! the right-hand side and mirrored.

use crate::driveline::{BrakeParams, DrivelineParams};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Front double-wishbone corner (right-hand side; the left is the mirror image).
#[derive(Clone, Debug)]
pub struct FrontCorner {
    pub wheel_centre: Vector3<f64>,
    pub lower_ball_joint: Vector3<f64>,
    pub upper_ball_joint: Vector3<f64>,
    pub tie_rod_outer: Vector3<f64>,
    /// Frame node names (without side suffix) of the inner pivots.
    pub lower_front_node: String,
    pub lower_rear_node: String,
    pub upper_front_node: String,
    pub upper_rear_node: String,
    pub rack_node: String,
    /// Inner tie-rod joint relative to the rack mount node, rack centred.
    pub tie_rod_inner_offset: Vector3<f64>,
    /// Coil-over: frame node at the top; the bottom is on the lower ball joint.
    pub coilover_node: String,
    /// Unsprung assembly (upright, hub, brake, wheel, tyre, share of links).
    pub mass: f64,
    pub cg: Vector3<f64>,
    /// Principal inertia about the CG (non-spinning parts), chassis axes [kg m²].
    pub inertia: Vector3<f64>,
    /// Static camber [deg] (negative: top of the wheel inwards) and toe-in per side [deg],
    /// set at the hub/upright (shims, track-rod length).
    pub static_camber_deg: f64,
    pub static_toe_in_deg: f64,
    /// Caster adjustment [deg] added to the ball-joint geometry by moving the upper ball
    /// joint fore/aft (wishbone shims); positive = more caster.
    pub caster_adjust_deg: f64,
}

/// de Dion rear axle (right-hand points given; mirrored where paired).
#[derive(Clone, Debug)]
pub struct DeDion {
    pub wheel_centre: Vector3<f64>,
    /// Lower A-frame apex on the tube centre.
    pub a_frame_apex: Vector3<f64>,
    pub a_frame_node: String,
    /// Radius arm: point on the hub carrier and the frame node it runs forward to.
    pub radius_arm_body: Vector3<f64>,
    pub radius_arm_node: String,
    pub coilover_body: Vector3<f64>,
    pub coilover_node: String,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
    pub static_camber_deg: f64,
    pub static_toe_in_deg: f64,
}

/// Coil-over spring/damper unit with bump and droop stops.
#[derive(Clone, Debug)]
pub struct CoilOver {
    /// Spring rate [N/m] (preload is set by the perch so the car sits at design height).
    pub rate: f64,
    /// Damping in compression / extension [N s/m].
    pub bump_damping: f64,
    pub rebound_damping: f64,
    /// Compression from design length before the bump rubber touches [m], and its rate.
    pub bump_gap: f64,
    pub bump_rate: f64,
    /// Extension from design length before the droop stop [m], and its initial rate
    /// (progressive: doubles after 10 mm, like the bump rubber).
    pub droop_gap: f64,
    pub droop_rate: f64,
    /// Spring perch adjustment [m]: lengthens the spring's free length from the value that
    /// gives design ride height (positive raises that corner).
    pub perch_offset: f64,
}

impl CoilOver {
    /// Force along the unit, positive pushing the ends apart. `free_length` from the perch.
    pub fn force(&self, free_length: f64, design_length: f64, len: f64, len_rate: f64) -> f64 {
        let spring = (self.rate * (free_length - len)).max(0.0);
        let damper = if len_rate > 0.0 { -self.rebound_damping * len_rate } else { -self.bump_damping * len_rate };
        let mut f = spring + damper;
        let x = (design_length - self.bump_gap) - len;
        if x > 0.0 {
            // Progressive rubber: rate doubles after 10 mm.
            f += self.bump_rate * x * (1.0 + x / 0.010);
        }
        let x = len - (design_length + self.droop_gap);
        if x > 0.0 {
            // Progressive top-out stop, same law as the bump rubber. A linear stop could be
            // pulled (e.g. by a tyre loaded with the car on its side) far enough to drive the
            // linkage to its kinematic limit (de Dion ~0.36 m droop, front ~0.26 m), where
            // the wheel-height coordinate is singular and the pose solve has no solution.
            f -= self.droop_rate * x * (1.0 + x / 0.010);
        }
        f
    }
}

#[derive(Clone, Debug)]
pub struct Steering {
    /// Rack displacement at full steering-wheel lock (`steer = ±1`) [m].
    pub rack_travel: f64,
    /// Rack travel per steering-wheel radian [m/rad] (for steering torque).
    pub rack_per_rad: f64,
    /// Driver hands/column lag between commanded and actual rack position [s].
    pub tau: f64,
}

#[derive(Clone, Debug)]
pub struct Aero {
    pub rho: f64,
    /// Drag area Cd·A [m²].
    pub cda: f64,
    /// Lift areas Cl·A acting at the front and rear axle [m²] (positive = lift).
    pub cla_front: f64,
    pub cla_rear: f64,
    /// Drag centre of pressure (chassis frame).
    pub centre_of_pressure: Vector3<f64>,
}

/// Every physical parameter of the car.
#[derive(Clone, Debug)]
pub struct CarParams {
    /// Largest integration step; `Car::step` subdivides longer steps [s].
    pub max_step: f64,
    /// Number of retained elastic frame modes (0 = rigid chassis), capped at `flex_cap_hz`.
    pub n_flex: usize,
    pub flex_cap_hz: f64,
    /// Modal damping ratio of the frame.
    pub modal_damping: f64,
    pub gravity: f64,
    pub frame: FrameDef,
    pub frame_params: FrameParams,
    pub wheelbase: f64,
    pub track_front: f64,
    pub track_rear: f64,
    pub front: FrontCorner,
    pub rear: DeDion,
    pub front_coilover: CoilOver,
    pub rear_coilover: CoilOver,
    /// Front anti-roll bar, as force per metre of left/right wheel travel difference [N/m].
    pub front_arb: f64,
    pub tyre_front: TyreParams,
    pub tyre_rear: TyreParams,
    pub engine: EngineParams,
    pub driveline: DrivelineParams,
    pub brakes: BrakeParams,
    pub aero: Aero,
    pub steering: Steering,
    /// Static cross weight (FL+RR)/total set by the spring perches.
    pub cross_weight: f64,
    /// Gear selected at start / after reset (−1 R, 0 N, 1..5).
    pub start_gear: i32,
    /// Settling time used by `Car::new` [s].
    pub settle_time: f64,
}

impl CarParams {
    /// The lightweight open-wheel roadster (2.0 l engine) with a 75 kg driver.
    pub fn roadster() -> CarParams {
        let v = Vector3::new;
        let wheelbase = 2.225;
        let track_front = 1.336;
        let track_rear = 1.316;
        let xf = wheelbase / 2.0;
        let xr = -wheelbase / 2.0;
        // Design wheel-centre height: tyre radius minus static deflection (~8 mm).
        let wc_y = 0.262;
        CarParams {
            max_step: 0.001,
            n_flex: 6,
            flex_cap_hz: 150.0,
            modal_damping: 0.03,
            gravity: 9.81,
            frame: FrameDef::roadster(),
            frame_params: FrameParams::default(),
            wheelbase,
            track_front,
            track_rear,
            front: FrontCorner {
                wheel_centre: v(xf, wc_y, track_front / 2.0),
                lower_ball_joint: v(xf, 0.135, 0.590),
                upper_ball_joint: v(1.090, 0.395, 0.560),
                tie_rod_outer: v(1.230, 0.180, 0.600),
                lower_front_node: "LF".into(),
                lower_rear_node: "LR".into(),
                upper_front_node: "UF".into(),
                upper_rear_node: "UR".into(),
                rack_node: "RK".into(),
                tie_rod_inner_offset: v(0.0, -0.004, 0.120),
                coilover_node: "CT".into(),
                mass: 22.0,
                cg: v(xf, 0.255, 0.640),
                inertia: v(0.35, 0.35, 0.10),
                static_camber_deg: -1.7,
                static_toe_in_deg: 0.0,
                caster_adjust_deg: 0.0,
            },
            rear: DeDion {
                wheel_centre: v(xr, wc_y, track_rear / 2.0),
                a_frame_apex: v(-1.150, 0.170, 0.0),
                a_frame_node: "AB".into(),
                radius_arm_body: v(xr, 0.330, 0.560),
                radius_arm_node: "BM".into(),
                coilover_body: v(-1.135, 0.300, 0.530),
                coilover_node: "QT".into(),
                mass: 62.0,
                cg: v(-1.105, 0.255, 0.0),
                inertia: v(18.0, 18.5, 1.5),
                static_camber_deg: -0.6,
                static_toe_in_deg: 0.05,
            },
            front_coilover: CoilOver {
                rate: 21_000.0,
                bump_damping: 2_000.0,
                rebound_damping: 3_800.0,
                bump_gap: 0.040,
                bump_rate: 150_000.0,
                droop_gap: 0.060,
                droop_rate: 300_000.0,
                perch_offset: 0.0,
            },
            rear_coilover: CoilOver {
                rate: 33_000.0,
                bump_damping: 1_800.0,
                rebound_damping: 3_300.0,
                bump_gap: 0.045,
                bump_rate: 150_000.0,
                droop_gap: 0.070,
                droop_rate: 300_000.0,
                perch_offset: 0.0,
            },
            front_arb: 4_000.0,
            tyre_front: TyreParams::front(),
            tyre_rear: TyreParams::rear(),
            engine: EngineParams::i4_2000(),
            driveline: DrivelineParams::roadster(),
            brakes: BrakeParams::roadster(),
            aero: Aero {
                rho: 1.225,
                cda: 0.92,
                cla_front: 0.10,
                cla_rear: 0.05,
                centre_of_pressure: v(0.0, 0.45, 0.0),
            },
            steering: Steering { rack_travel: 0.050, rack_per_rad: 0.0088, tau: 0.02 },
            cross_weight: 0.5,
            start_gear: 1,
            settle_time: 3.0,
        }
    }
}
