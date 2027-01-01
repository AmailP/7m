//! Whole-car model: flat state vector, derivative evaluation, RK4 stepping and the public
//! API used by the app.

use crate::axle::{side_name, Attach, StrutBuilt, UnitLaw};
use crate::chassis::{quat_derivative, FlexTable, NodeSet, MAX_FLEX, MAX_PICKUPS};
use crate::driveline::{auto_clutch_fraction, solve_rotation, CentreInput, DiffMount, FinalDrive, Forward, Gearbox, LowRange, RotInput, TransferPlace};
use crate::engine::RPM_TO_RADS;
use crate::frame::{FrameModel, Tube};
use crate::integrate::rk4_step;
use crate::knuckle::{KnuckleMotion, KnucklePair};
use crate::params::{CarParams, CoilOver};
use crate::suspension::{
    assembly_dynamics, static_spring_forces, AssemblyDef, ChassisEnds, ChassisMotion, Kinematics, Pose, MAX_COORDS,
};
use crate::soil::{dig_rate, slip_sinkage_factor, wheel_on_soil_near, SoilTyre};
use crate::terrain::{Flat, Terrain};
use crate::twist::{PairMotion, TwistPair};
use crate::tyre::{angle_wrap, Slide, TyreInput, TyreParams};
use std::sync::Arc;
use nalgebra::{
    Isometry3, Matrix3, Matrix4, Matrix6, Point3, Quaternion, Rotation3, Translation3, UnitQuaternion, Vector3, Vector4,
    Vector6,
};

/// Most unsprung assemblies a car can have (one per wheel).
pub const MAX_ASM: usize = 4;
/// Most spring/damper units a car can have.
const MAX_SPRINGS: usize = 12;

// ---- State layout ----------------------------------------------------------------------
const P: usize = 0; // sprung CG position, world (3)
const Q: usize = 3; // orientation chassis→world, quaternion w x y z (4)
const V: usize = 7; // sprung CG velocity, world (3)
const W: usize = 10; // angular velocity, chassis axes (3)
const S: usize = 13; // suspension coordinates FL, FR, RL, RR (4)
const SD: usize = 17; // their rates (4)
const RACK: usize = 21; // steering rack displacement (1)
const SPIN: usize = 22; // wheel spin speeds, positive rolling forward (4)
const ANG: usize = 26; // wheel spin angles (4)
const EX: usize = 30; // tyre carcass deflection, longitudinal (4)
const EY: usize = 34; // tyre carcass deflection, lateral (4)
const ENG: usize = 38; // engine speed (1)
const MAN: usize = 39; // manifold state (1)
const MQ: usize = 40; // modal coordinates (MAX_FLEX)
const MQD: usize = MQ + MAX_FLEX; // modal rates (MAX_FLEX)
/// Length of the flat state vector as `Car::state` gives it.
pub const STATE_LEN: usize = MQD + MAX_FLEX;
const DUG: usize = STATE_LEN; // ground dug out under each wheel on soil [m] (4; see `soil`)
const TURBO: usize = DUG + 4; // turbocharger: rotor speed [rad/s], pressure before the throttle above the ambient [Pa] (2)
const N_X: usize = TURBO + 2;
type State = [f64; N_X];

/// Driver inputs. All in the stated ranges.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    /// −1 (full left) .. 1 (full right), fraction of steering-wheel lock.
    pub steer: f64,
    /// 0..1
    pub throttle: f64,
    pub brake: f64,
    /// Clutch pedal, 1 = fully pressed (disengaged).
    pub clutch: f64,
    pub handbrake: f64,
    /// Edge-triggered by the caller.
    pub shift_up: bool,
    pub shift_down: bool,
}

/// Per-wheel telemetry. Order 0 FL, 1 FR, 2 RL, 3 RR.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelTelemetry {
    /// Vertical load [N].
    pub fz: f64,
    /// Longitudinal / lateral tyre force in the contact frame [N] (lateral positive right).
    pub fx: f64,
    pub fy: f64,
    /// Slip ratio and slip angle [rad] (kinematic, steady-state definitions).
    pub kappa: f64,
    pub alpha: f64,
    /// Camber [rad], negative = top leaning inboard.
    pub camber: f64,
    /// Wheel travel from design ride height [m], positive = bump (on an axle with steering
    /// knuckles that of the axle's end: where the wheel's centre stands straight ahead).
    pub travel: f64,
    /// Spin speed [rad/s], positive rolling forward.
    pub spin_speed: f64,
    /// 0 (gripping) .. 1 (fully sliding), for skid marks and smoke.
    pub sliding: f64,
    /// Effective contact point on the road, world.
    pub contact: Point3<f64>,
    /// Effective road-plane normal at the contact (world; up on flat ground).
    pub normal: Vector3<f64>,
    /// Terrain height under the wheel centre [m].
    pub terrain_height: f64,
    /// On ground that gives way: how far the tyre's flat has sunk below the soil's surface
    /// [m] (0 on rigid ground).
    pub sinkage: f64,
    /// How far from the wheel's centre, against `normal`, the plane lies that the tyre stands on
    /// [m]: the road's, or the bottom of its rut. In the air the ground's height under the centre.
    pub road: f64,
    /// Where its contact patch stands against the rim, as the carcass gives: forward and to the
    /// right along the road [m].
    pub carcass: [f64; 2],
}

/// Live telemetry (evaluated at the start of the most recent step).
#[derive(Clone, Copy, Debug, Default)]
pub struct Telemetry {
    pub time: f64,
    /// Forward speed of the sprung CG [m/s].
    pub speed: f64,
    pub rpm: f64,
    /// −1 reverse, 0 neutral, 1..5.
    pub gear: i32,
    /// Throttle actually acting on the engine (manifold state, 0..1).
    pub throttle_actual: f64,
    /// Net engine torque on the crank [Nm].
    pub engine_torque: f64,
    /// With a turbocharger: the pressure before the throttle above the ambient [Pa], and the rotor's speed [rpm]. 0 without.
    pub boost: f64,
    pub turbo_rpm: f64,
    /// Accelerometer at the sprung CG in chassis axes [g] (at rest vert = +1).
    pub long_g: f64,
    pub lat_g: f64,
    pub vert_g: f64,
    /// Yaw rate about chassis Y [rad/s], positive turning left.
    pub yaw_rate: f64,
    pub wheels: [WheelTelemetry; 4],
    /// Steering-wheel torque from the tie-rod forces [Nm]: in the driver's hands, after the
    /// power assistance if the car has it (`Steering::assist`).
    pub rack_torque: f64,
    /// Rack displacement [m] (with steering knuckles: the drop arm's ball along its arc).
    pub rack: f64,
    /// How far past the knuckles' stops the driver asks the rack to go [m], signed as `rack`: 0
    /// between the stops and on a car without them. The steering wheel of a real car is stopped there.
    pub rack_past_stop: f64,
    /// Modal amplitudes (first `n_modes` valid).
    pub modal: [f64; MAX_FLEX],
    pub n_modes: usize,
    /// Frame twist between front and rear axle planes [deg].
    pub frame_twist_deg: f64,
    /// Clutch slip, engine minus gearbox input [rpm].
    pub clutch_slip: f64,
    /// Clutch torque transmitted [Nm].
    pub clutch_torque: f64,
    /// Total underbody (frame/sump) ground contact force [N].
    pub underbody_force: f64,
    /// LSD locking torque of the driven axle, transferred from its right to its left
    /// wheel [Nm] (positive: left driven harder).
    pub lsd_torque: f64,
    /// Torque of the engaged part-time transfer on the driven axle's carrier [Nm] (the
    /// other axle's carrier gets −ratio times it): drive to the other axle is negative,
    /// wind-up shows as torque at no drive. 0 with the lever out. With a centre differential
    /// the torque on the other axle's carrier, negative while it is driven.
    pub transfer_torque: f64,
    /// Torque of the centre differential's viscous coupling [Nm], given to the axle the
    /// gearbox sits at and taken from the other (0 without one).
    pub viscous_torque: f64,
    /// Torque each half shaft gives its wheel [Nm] (0 on an axle that is not driven).
    pub halfshaft: [f64; 4],
    /// Mean front road-wheel steer angle relative to the chassis [rad], positive left.
    pub road_wheel_angle: f64,
    /// Coil-over compression from its design length [m], positive = bump, per unit (FL,
    /// FR, RL, RR). The bump rubber touches at `bump_gap`, the droop stop at `-droop_gap`.
    pub coil_defl: [f64; 4],
    /// Gearbox without synchromesh: input-shaft speed [rpm], and while the lever is pushed
    /// against dogs that do not match, their relative speed [rpm] and the grind torque at
    /// the dogs [Nm] (0 otherwise; for sound and feel). 0 on a synchromesh box.
    pub gearbox_input_rpm: f64,
    pub grind_rpm: f64,
    pub grind_torque: f64,
    /// Gearbox without synchromesh: grind intensity, dog-tip impacts per second (for
    /// sound).
    pub grind_rate: f64,
    /// The gearbox's last refusal (`ShiftRefusal::code`: 0 none and so on).
    pub shift_refusal: i32,
}

/// Static data derived at construction (for reports and tests).
#[derive(Clone, Debug, Default)]
pub struct CarInfo {
    pub total_mass: f64,
    pub sprung_mass: f64,
    pub unsprung_mass: f64,
    /// Sprung CG and inertia about it (chassis frame/axes).
    pub sprung_cg: Vector3<f64>,
    pub sprung_inertia: Matrix3<f64>,
    /// Whole-car CG (design pose, everyone aboard).
    pub cg: Vector3<f64>,
    /// Corner loads used to set the perches [N] (FL, FR, RL, RR): without what is put aboard
    /// after the springs are set (`FrameDef::aboard`, a passenger).
    pub design_loads: [f64; 4],
    pub frame_tube_mass: f64,
    pub frame_panel_mass: f64,
    pub frame_nodes: usize,
    pub frame_tubes: usize,
    pub frame_elements: usize,
    pub rigid_modes: usize,
    pub torsional_stiffness: f64,
    pub elastic_freqs_hz: Vec<f64>,
    pub retained_freqs_hz: Vec<f64>,
    /// Coil-over motion ratios dL/ds (FL, FR, RL, RR; on a beam axle for that wheel's
    /// heave, both coordinates together).
    pub motion_ratio: [f64; 4],
    /// Ride wheel rates [N/m] and ride frequencies [Hz] per axle (front, rear); the
    /// frequencies under `design_loads`.
    pub wheel_rate: [f64; 2],
    pub ride_freq_hz: [f64; 2],
    /// Static spring forces at design [N] (FL, FR, RL, RR).
    pub spring_preload: [f64; 4],
    /// Front right wheel toe-in [deg] and camber [deg] at −30 mm, 0, +30 mm travel
    /// (bump steer and camber gain from the linkage geometry).
    pub front_toe_deg: [f64; 3],
    pub front_camber_deg: [f64; 3],
    /// Road-wheel steer angle of the front right wheel at full lock [deg].
    pub full_lock_deg: f64,
    /// How long the car was given to come to a stand after its settling [s]: 0 for one that stood already.
    pub stood_after: f64,
}

#[derive(Clone, Copy, Debug)]
struct WheelDef {
    asm: usize,
    coord: usize,
    side: f64,
    /// Wheel orientation relative to the assembly (static camber/toe).
    rot_static: Matrix3<f64>,
    /// Spin axis (left-pointing) in assembly axes.
    axis: Vector3<f64>,
    front: bool,
    inertia: f64,
    /// A transfer's propeller shaft and final drive, half on each of the coupled axle's
    /// wheels (see `Transfer::shaft_inertia`), when they turn with the wheels.
    shaft: f64,
    peak: (f64, f64),
}

impl WheelDef {
    /// Spin inertia with or without the share of the propeller shaft and final drive.
    fn spin_inertia(&self, shaft_on: bool) -> f64 {
        if shaft_on && self.shaft > 0.0 {
            self.inertia + self.shaft
        } else {
            self.inertia
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SpringInst {
    asm: usize,
    body: Vector3<f64>,
    pickup: usize,
    /// Second body node and its share of the reaction (a leaf's shackle; see
    /// `axle::SpringMount`); the unit then acts towards the shared point + `offset`.
    second: Option<(usize, f64)>,
    offset: Vector3<f64>,
    free_length: f64,
    design_length: f64,
    /// 0 front, 1 rear: whose spring/damper rates it uses.
    axle: usize,
    law: UnitLaw,
    /// A torsion unit's arm at design: from its pivot to its point, square to its axis
    /// (chassis axes); zero for the other laws. Its "length" is the arc r0·θ, θ the arm's
    /// angle from design (0 at design), so `free_length` is the bar's preload angle times
    /// |r0|.
    r0: Vector3<f64>,
}

impl SpringInst {
    /// Body end of the unit and its velocity (chassis frame).
    fn top(&self, ppos: &[Vector3<f64>; MAX_PICKUPS], pvel: &[Vector3<f64>; MAX_PICKUPS]) -> (Vector3<f64>, Vector3<f64>) {
        match self.second {
            None => (ppos[self.pickup], pvel[self.pickup]),
            Some((p2, w)) => (
                ppos[self.pickup] * (1.0 - w) + ppos[p2] * w + self.offset,
                pvel[self.pickup] * (1.0 - w) + pvel[p2] * w,
            ),
        }
    }

    /// Spring rate of the unit while it carries `force` [N/m] (0 for a damper).
    fn rate(&self, p: &CarParams, force: f64) -> f64 {
        match self.law {
            UnitLaw::CoilOver | UnitLaw::Spring => p.coilover(self.axle).rate_under(force),
            UnitLaw::Damper | UnitLaw::DamperBare | UnitLaw::Stops => 0.0,
            UnitLaw::Leaf { rate, .. } => rate,
            UnitLaw::Torsion { rate, .. } => rate / self.r0.norm_squared(),
        }
    }

    /// The free length with which the unit pushes with `force` in the design pose, its perch
    /// adjustment included.
    fn trimmed(&self, p: &CarParams, force: f64) -> f64 {
        let co = p.coilover(self.axle);
        let free = match self.law {
            UnitLaw::CoilOver | UnitLaw::Spring => co.length_under(force, self.design_length),
            _ => self.design_length + force / self.rate(p, force),
        };
        free + co.perch_offset
    }

    /// A torsion unit at its point `pt` with its pivot at `top` (chassis frame): its
    /// length (the arc |r0|·θ), the unit direction of increasing θ at the point, and the
    /// arm's radius across the axis.
    fn torsion(
        &self,
        pt: Vector3<f64>,
        top: Vector3<f64>,
        axis: Vector3<f64>,
    ) -> (f64, Vector3<f64>, f64) {
        let r = pt - top;
        let rp = r - axis * axis.dot(&r);
        let rn = rp.norm();
        let theta = axis.dot(&self.r0.cross(&rp)).atan2(self.r0.dot(&rp));
        (self.r0.norm() * theta, axis.cross(&rp) / rn, rn)
    }

    /// Direction of the unit's force on the assembly per unit of positive force, at
    /// design (`body` the point's design position, chassis frame).
    fn design_dir(
        &self,
        body: Vector3<f64>,
        ppos: &[Vector3<f64>; MAX_PICKUPS],
        pvel: &[Vector3<f64>; MAX_PICKUPS],
    ) -> Vector3<f64> {
        match self.law {
            UnitLaw::Torsion { axis, .. } => axis.cross(&self.r0).normalize(),
            _ => (body - self.top(ppos, pvel).0).normalize(),
        }
    }
}

/// Anti-roll bar on an axle: forces at its two wheel centres, the moment reacted by `set`;
/// or a coupling of the suspension kind's own (`own`: points on the left and right
/// assemblies relative to their design CGs, their design heights, and the rate), acting
/// on those points' vertical travel difference.
#[derive(Clone, Copy, Debug)]
struct ArbInst {
    axle: usize,
    set: NodeSet,
    own: Option<([Vector3<f64>; 2], [f64; 2], f64)>,
}

/// Where a final drive's housing reaction goes.
#[derive(Clone, Copy, Debug)]
enum Reaction {
    Body(NodeSet),
    /// Assembly index (live axle).
    Axle(usize),
}

/// A final drive: its axle, input-shaft axis (chassis axes) and housing reaction.
#[derive(Clone, Copy, Debug)]
struct FinalInst {
    axle: usize,
    axis: Vector3<f64>,
    reaction: Reaction,
    /// Reduction gears in the axle's hubs (`Axle::hub_reduction`).
    hub: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
struct Cache {
    poses: [Pose; MAX_ASM],
    /// A twist-beam axle's parameters (warm start) and its motion at the last evaluation.
    phi: [f64; 2],
    pair: Option<PairMotion>,
    /// A twist-beam axle's compliance steer at the last evaluation [rad].
    steer: f64,
    /// Each tyre's deflection on soil at the last evaluation [m] (warm start; NaN off
    /// soil).
    soil_d: [f64; 4],
}

#[derive(Clone, Copy, Debug)]
struct Inputs {
    /// Permanent set of each wheel's suspension after a load above `Rim::max` [m].
    collapse: [f64; 4],
    /// Permanent crush of each body contact point after a load above `BodyContact::max` [m].
    under_set: [f64; MAX_UNDER],
    /// Each wheel's rut (deepest compression of the soil under it) [m] (see `soil`; the
    /// ground its slip has dug out is in the state, `DUG`).
    soil_rut: [f64; 4],
    rack_cmd: f64,
    throttle: f64,
    brake: f64,
    handbrake: f64,
    clutch_pedal: f64,
    ratio: Option<f64>,
    gbox_ratio: f64,
    efficiency: f64,
    shift_factor: f64,
    clutch_locked: bool,
    fuel: f64,
    blip_ratio: Option<f64>,
    /// Part-time transfer engaged (and present).
    transfer: bool,
    ext_force: Vector3<f64>,
    ext_moment: Vector3<f64>,
}

/// Camber [deg] over which the tread model hands over to sidewall sliding (see eval),
/// and the regularisation speed of that sliding friction [m/s].
const SIDE_GAMMA_DEG: [f64; 2] = [35.0, 55.0];
const SIDE_V0: f64 = 0.1;
/// Speed over which a soil's motion resistance fades in [m/s]: a rut holds a wheel at
/// rest up to its resistance (taken equal to the rolling compaction resistance:
/// assumption), creeping at about SOIL_V0 × (push / resistance) (about 1 cm/s for a car
/// on a 10 % slope of dry sand). Chosen small, within what the 1 ms RK4 step allows: the
/// regularisation is a damper R / SOIL_V0; at worst R near the car's weight (a wheel
/// climbing out of a deep hole), about 4-5e5 N s/m on 600-1000 kg, an eigenvalue of
/// 500-700 1/s, h λ 0.5-0.7 against RK4's 2.8 on the real axis (reviewer's estimate;
/// the rough-driving test runs it). A true static hold would need a stick state per
/// wheel (not modelled).
const SOIL_V0: f64 = 0.02;

/// Weight of sidewall sliding at camber `gamma` [rad]: 0 up to 35 deg, 1 from 55 deg.
fn side_weight(gamma: f64) -> f64 {
    let t = ((gamma.abs().to_degrees() - SIDE_GAMMA_DEG[0]) / (SIDE_GAMMA_DEG[1] - SIDE_GAMMA_DEG[0])).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Radial elements of the enveloping tyre contact, per lateral station.
const N_EL: usize = 21;
/// Angular half-range of the radial elements around the in-plane downward direction.
const EL_HALF_ANGLE_DEG: f64 = 70.0;
/// Lateral stations across the tread (at −w/3, 0, +w/3).
const N_ST: usize = 3;
/// Samples of the flat-ground radial-element force curve.
const ENV_N: usize = 400;
const ENV_STEP: f64 = 0.0005;
/// Body contact points against the ground (frame nodes plus small offsets): the
/// underbody, and the upper frame for a car on its side or roof (see `BodyContact`). 48:
/// the minibus's 16 frame pairs and 8 skin pairs (only the points a car lists are visited).
const MAX_UNDER: usize = 48;
/// Directions probed round a body contact point under the ground for a steep face
/// (`Model::face`).
const FACE_DIRS: usize = 8;
/// How far out the face probe looks, in units of the point's depth under the ground
/// straight above it: a slope gentler than 1 in 3 (18 degrees) is taken as level (its
/// true depth across the slope is within 5 % of the depth straight down).
const FACE_REACH: f64 = 3.0;
/// The face probe's first step out along a direction, as a fraction of its reach; it
/// doubles from there until the ground falls under the point (`FACE_STEPS` steps to the
/// reach), so the crossing found is the nearest one to within a factor of 2 of its
/// distance, never one beyond a nearer dip.
const FACE_STEPS: usize = 6;
/// Bisection steps between the last step that found ground and the first that did not
/// (2^-7 of that interval: under 1 % of the distance).
const FACE_BISECT: usize = 7;

/// Flat-ground force of one station's radial elements vs deflection (unit element
/// stiffness), used to map an enveloped force back to an equivalent deflection.
#[derive(Clone)]
struct EnvTable {
    g: [f64; ENV_N],
    cos: [f64; N_EL],
    sin: [f64; N_EL],
}

impl EnvTable {
    fn new(radius: f64) -> EnvTable {
        let mut cos = [0.0; N_EL];
        let mut sin = [0.0; N_EL];
        for i in 0..N_EL {
            let th = (-EL_HALF_ANGLE_DEG + 2.0 * EL_HALF_ANGLE_DEG * i as f64 / (N_EL - 1) as f64).to_radians();
            cos[i] = th.cos();
            sin[i] = th.sin();
        }
        let mut g = [0.0; ENV_N];
        for (k, gk) in g.iter_mut().enumerate() {
            let d = k as f64 * ENV_STEP;
            *gk = (0..N_EL).map(|i| (radius - (radius - d) / cos[i]).max(0.0) * cos[i]).sum();
        }
        EnvTable { g, cos, sin }
    }

    /// Equivalent flat-ground deflection for an element force magnitude.
    fn deflection(&self, f: f64) -> f64 {
        if f <= 0.0 {
            return 0.0;
        }
        let n = ENV_N - 1;
        if f >= self.g[n] {
            let slope = (self.g[n] - self.g[n - 1]) / ENV_STEP;
            return n as f64 * ENV_STEP + (f - self.g[n]) / slope;
        }
        let (mut lo, mut hi) = (0usize, n);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if self.g[m] <= f {
                lo = m;
            } else {
                hi = m;
            }
        }
        let t = (f - self.g[lo]) / (self.g[hi] - self.g[lo]);
        (lo as f64 + t) * ENV_STEP
    }
}

/// Result of the enveloping contact of one wheel.
struct Contact {
    /// Penetration along the effective road normal [m] (≤ 0: no contact).
    pen: f64,
    normal: Vector3<f64>,
    point: Vector3<f64>,
    /// The wheel is behind a steep face and pushed back out through it (`Model::behind_face`).
    through_face: bool,
}

#[derive(Clone)]
struct Model {
    p: CarParams,
    terrain: Arc<dyn Terrain>,
    env: [EnvTable; 2],
    under: [(usize, Vector3<f64>); MAX_UNDER],
    n_under: usize,
    frame: FrameModel,
    flex: FlexTable,
    /// Unsprung assemblies, front axle first, left before right (first `n_asm` valid).
    asm: [AssemblyDef; MAX_ASM],
    n_asm: usize,
    asm_names: [&'static str; MAX_ASM],
    /// Wheel of each assembly coordinate.
    asm_wheels: [[usize; MAX_COORDS]; MAX_ASM],
    /// Spring/damper units: the load-carrying unit of each wheel (FL, FR, RL, RR), then
    /// separate dampers (first `n_springs` valid).
    springs: [SpringInst; MAX_SPRINGS],
    n_springs: usize,
    /// Strut friction data of each assembly that is a strut.
    struts: [Option<StrutBuilt>; MAX_ASM],
    wheels: [WheelDef; 4],
    arbs: [Option<ArbInst>; 2],
    engine_set: NodeSet,
    /// Final drives: the driven axle's, then the transfer's.
    finals: [Option<FinalInst>; 2],
    /// Axle the gearbox drives and its wheels.
    driven_axle: usize,
    driven_wheels: [usize; 2],
    m_s: f64,
    i_s: Matrix3<f64>,
    r_cg: Vector3<f64>,
    twist_coef: [f64; MAX_FLEX],
    /// A twist-beam axle: its two halves are solved together (`crate::twist`).
    twist: Option<TwistPair>,
    /// Steering knuckles of the front and rear axle, on a rigid axle that has them.
    knuckles: [Option<KnucklePair>; 2],
}

/// One wheel on soil at the start of a step.
#[derive(Clone, Copy, Debug, Default)]
struct SoilOut {
    /// Over soil (in contact or not).
    on: bool,
    /// Compression of the soil under the flat [m], where the dug-out ground heads [m],
    /// the contact length [m].
    compression: f64,
    dug_target: f64,
    length: f64,
    /// Speed of the contact over the ground, its regularised heading speed (rolling out
    /// of a dug hole) and the tread's slip over the soil [m/s].
    v_travel: f64,
    v_roll: f64,
    v_slip: f64,
}

/// Diagnostics shared by all evaluations of one call.
struct EvalOut {
    tele: Telemetry,
    /// Rim penetration per wheel beyond bottoming, before the wheel's collapse [m].
    rim_pen: [f64; 4],
    /// Ground penetration per body contact point, before its crush [m].
    under_pen: [f64; MAX_UNDER],
    /// Each wheel's state on soil, for the rut and the dug-out ground (`Car::step`).
    soil: [SoilOut; 4],
    /// Driveline reaction torques (chassis axes): engine unit, the driven final drive's
    /// housing, the other final drive's housing; and the torques on the rotating parts:
    /// the crank (combustion + clutch) and each wheel's half shaft.
    #[cfg_attr(not(test), allow(dead_code))]
    reactions: [Vector3<f64>; 3],
    #[cfg_attr(not(test), allow(dead_code))]
    rotating: [Vector3<f64>; 5],
    /// Input-shaft torques of the driven and the other final drive, and the half-shaft
    /// torques (scalars, about the axes above).
    #[cfg_attr(not(test), allow(dead_code))]
    t_in: [f64; 2],
    #[cfg_attr(not(test), allow(dead_code))]
    halfshaft: [f64; 4],
}

impl Default for EvalOut {
    fn default() -> Self {
        EvalOut {
            tele: Telemetry::default(),
            rim_pen: [0.0; 4],
            under_pen: [0.0; MAX_UNDER],
            soil: [SoilOut::default(); 4],
            reactions: [Vector3::zeros(); 3],
            rotating: [Vector3::zeros(); 5],
            t_in: [0.0; 2],
            halfshaft: [0.0; 4],
        }
    }
}

impl Model {
    /// Ray from `hub` along unit `u`: deflection of a radial element of length `r` against
    /// the terrain (0 if the ray's tip is above the surface). `g0` = hub height above the
    /// terrain directly below it.
    fn ray(&self, hub: &Vector3<f64>, u: &Vector3<f64>, r: f64, g0: f64) -> f64 {
        let t = &*self.terrain;
        let g = |s: f64| {
            let q = hub + u * s;
            q.y - t.height_near(q.x, q.z, q.y)
        };
        let g_hi = g(r);
        if g_hi >= 0.0 {
            return 0.0;
        }
        if g0 <= 0.0 {
            return r;
        }
        let (mut lo, mut hi, mut glo, mut ghi) = (0.0, r, g0, g_hi);
        // First guess: locally flat surface at the tip.
        let mut s = if u.y < -0.2 { (r + g_hi / -u.y).clamp(0.0, r) } else { r * g0 / (g0 - g_hi) };
        let mut side = 0;
        for _ in 0..16 {
            let gs = g(s);
            if gs.abs() < 1e-6 {
                break;
            }
            if gs > 0.0 {
                lo = s;
                glo = gs;
                if side == 1 {
                    ghi *= 0.5;
                }
                side = 1;
            } else {
                hi = s;
                ghi = gs;
                if side == -1 {
                    glo *= 0.5;
                }
                side = -1;
            }
            if hi - lo < 1e-6 {
                break;
            }
            s = lo + (hi - lo) * glo / (glo - ghi);
        }
        r - s
    }

    /// Enveloping contact: radial elements in the wheel plane (±70° about the in-plane
    /// downward direction) at three lateral stations across the tread. Each station's
    /// element force resultant gives its direction and, through the flat-ground force
    /// curve, an equivalent deflection; the stations' effective contact points span the
    /// effective road plane. On flat ground this reproduces the single-point radial spring
    /// exactly (penetration = vertical penetration under the wheel centre, normal = up).
    /// `set` is the wheel's permanent set (`Car::collapse`), taken off its depth behind a face.
    fn contact(&self, front: bool, c: &Vector3<f64>, a: &Vector3<f64>, d: &Vector3<f64>, set: f64) -> Contact {
        let tyre = self.tyre(front);
        let env = &self.env[if front { 0 } else { 1 }];
        let r = tyre.radius;
        let ef = d.cross(a);
        let up = Vector3::y();
        let reach = r + tyre.width;
        let flat = self.terrain.flat_region(c.x - reach, c.x + reach, c.z - reach, c.z + reach);
        let mut dj = [0.0; N_ST];
        let mut psi = [Vector3::zeros(); N_ST];
        let mut pj = [Vector3::zeros(); N_ST];
        let hubs: [Vector3<f64>; N_ST] = std::array::from_fn(|j| c + a * ((j as f64 - 1.0) * tyre.width / 3.0));
        // Each station's hub height over the ground straight below it.
        let mut g0 = [0.0; N_ST];
        let mut face = None;
        if flat.is_none() {
            g0 = hubs.map(|h| h.y - self.terrain.height_near(h.x, h.z, h.y));
            face = self.behind_face(&hubs, &g0, a, r);
        }
        for j in 0..N_ST {
            if face.is_some() && g0[j] <= 0.0 {
                // (behind the face: the ground over it is not ground under it)
                continue;
            }
            let hub = hubs[j];
            match flat {
                Some(h) => {
                    if d.y < -1e-3 {
                        dj[j] = (r - (hub.y - h) / -d.y).max(0.0);
                    }
                    psi[j] = -d;
                }
                None => {
                    let mut f = Vector3::zeros();
                    for i in 0..N_EL {
                        let u = d * env.cos[i] + ef * env.sin[i];
                        let del = self.ray(&hub, &u, r, g0[j]);
                        if del > 0.0 {
                            f -= u * del;
                        }
                    }
                    let fm = f.norm();
                    if fm > 0.0 {
                        dj[j] = env.deflection(fm);
                        psi[j] = f / fm;
                    }
                }
            }
            pj[j] = hub - psi[j] * (r - dj[j]);
        }
        let sum: f64 = dj.iter().sum();
        // One contact per wheel: a wheel partly behind a face (a tyre scraping along a wall)
        // has the deeper of the two, the face's (past the set, which gives no push) or the
        // ground's under its other stations.
        if let Some(ct) = face {
            if sum <= 0.0 || ct.pen - set > sum / N_ST as f64 {
                return ct;
            }
        }
        if sum <= 0.0 {
            return Contact { pen: 0.0, normal: up, point: c + d * r, through_face: false };
        }
        let mut ps = Vector3::zeros();
        let mut point = Vector3::zeros();
        for j in 0..N_ST {
            ps += psi[j] * dj[j];
            point += pj[j] * (dj[j] / sum);
        }
        let ps = ps.normalize();
        let mut t = a.cross(&ps);
        if t.norm() < 1e-9 {
            return Contact { pen: 0.0, normal: up, point: c + d * r, through_face: false };
        }
        t = t.normalize();
        let first = (0..N_ST).find(|&j| dj[j] > 0.0).unwrap();
        let last = (0..N_ST).rev().find(|&j| dj[j] > 0.0).unwrap();
        let lat = if last > first { pj[last] - pj[first] } else { a - up * a.dot(&up) };
        let mut n = lat.cross(&t);
        if n.norm() < 1e-9 {
            n = ps;
        }
        let mut n = n.normalize();
        if n.dot(&ps) < 0.0 {
            n = -n;
        }
        let pen = (0..N_ST).map(|j| dj[j] * psi[j].dot(&n)).sum::<f64>() / N_ST as f64;
        Contact { pen, normal: n, point, through_face: false }
    }

    /// A wheel with its hub under the ground straight above it, beside a steep face (a wall
    /// whose top is felt as ground, a cut bank): it has gone in through the face, not down
    /// through the top, so the top is not ground under it and it is pushed back out as the
    /// body's points are (the underbody contact in `eval`). The same plane as theirs: through
    /// the ground straight above the hub and the face found beside it (`Model::face`), its
    /// normal nearly level behind a tall wall and nearly upright just under an edge. Against
    /// that plane the wheel is the radial spring it is on flat ground, with the plane in
    /// place of the ground: its reach towards the face is its radius times the cosine between
    /// its own plane and the normal, and its depth that reach and the hub's own depth. One
    /// plane, from the station deepest under the ground, for the stations under it (a mean
    /// over all three, as on the ground). The push acts at the hub: the part of the wheel
    /// between the hub and the face is what has been pressed in, and a point on the face,
    /// behind the hub, would turn the friction's lever round.
    ///
    /// `None` with every station's hub over the ground (any kerb, step, ramp or wall top the
    /// wheel stands or rolls on), with no face near (a hub driven into level ground, or just
    /// under an edge, where the face is over `FACE_REACH` depths away) and for a wheel
    /// exactly flat against the face, whose plane gives no direction for the tread. In a wall
    /// thinner than twice the hub's depth in it the nearest way out is the far side, as for
    /// the body's points.
    fn behind_face(&self, hubs: &[Vector3<f64>; N_ST], g0: &[f64; N_ST], a: &Vector3<f64>, r: f64) -> Option<Contact> {
        let deepest = (0..N_ST).min_by(|&i, &j| g0[i].total_cmp(&g0[j]))?;
        let pen = -g0[deepest];
        // (written so that a height that is not a number is no face either)
        if !(pen > 0.0 && pen.is_finite()) {
            return None;
        }
        let (s, u) = self.face(&hubs[deepest], pen)?;
        let l = pen.hypot(s);
        let n = Vector3::new(pen * u[0] / l, s / l, pen * u[1] / l);
        let cos = a.cross(&n).norm();
        if cos < 1e-9 {
            return None;
        }
        let (mut sum, mut point) = (0.0, Vector3::zeros());
        for (hub, _) in hubs.iter().zip(g0).filter(|(_, g)| **g <= 0.0) {
            let depth = pen * s / l - (hub - hubs[deepest]).dot(&n);
            let d = (r * cos + depth).max(0.0);
            sum += d;
            point += hub * d;
        }
        (sum > 0.0).then(|| Contact { pen: sum / N_ST as f64, normal: n, point: point / sum, through_face: true })
    }

    /// Speed of what the gearbox's final drive turns [rad/s]: the driven axle's carrier, or a
    /// centre differential's input, the mean of both carriers weighted by its shares.
    fn carrier(&self, x: &State) -> f64 {
        let of_axle = |axle: usize| 0.5 * (x[SPIN + 2 * axle] + x[SPIN + 2 * axle + 1]);
        let driven = of_axle(self.driven_axle);
        match &self.p.drive.centre {
            None => driven,
            Some(c) => c.driven_share * driven + (1.0 - c.driven_share) * of_axle(1 - self.driven_axle),
        }
    }

    fn tyre(&self, front: bool) -> &TyreParams {
        if front {
            &self.p.tyre_front
        } else {
            &self.p.tyre_rear
        }
    }

    /// Chassis ends of an assembly's links from deformed pickups and the rack.
    fn ends(
        &self,
        a: usize,
        ppos: &[Vector3<f64>; MAX_PICKUPS],
        pvel: &[Vector3<f64>; MAX_PICKUPS],
        rack: (f64, f64, f64),
    ) -> ChassisEnds {
        let mut e = ChassisEnds::default();
        if a >= self.n_asm {
            return e;
        }
        let def = &self.asm[a];
        for k in 0..def.n_links {
            let l = &def.links[k];
            e.pos[k] = ppos[l.pickup] + l.offset;
            e.vel[k] = pvel[l.pickup];
            if l.rack {
                e.pos[k].z += rack.0;
                e.vel[k].z += rack.1;
                e.acc[k].z += rack.2;
            }
        }
        e
    }

    /// Generalised coordinates of an assembly and their rates: its wheels' travels.
    fn coords(&self, a: usize, x: &State) -> ([f64; 2], [f64; 2]) {
        let w = self.asm_wheels[a];
        if self.asm[a].n_coords == 1 {
            ([x[S + w[0]], 0.0], [x[SD + w[0]], 0.0])
        } else {
            ([x[S + w[0]], x[S + w[1]]], [x[SD + w[0]], x[SD + w[1]]])
        }
    }

    fn rack_motion(&self, x: &State, inp: &Inputs) -> (f64, f64, f64) {
        let tau = self.p.steering.tau;
        let rv = (inp.rack_cmd - x[RACK]) / tau;
        (x[RACK], rv, -rv / tau)
    }

    /// All kinematics at a state (positions/velocities), used by eval and the getters.
    /// (Assemblies beyond `n_asm` get empty kinematics.)
    #[allow(clippy::type_complexity)]
    fn kinematics(&self, x: &State, inp_rack: (f64, f64, f64), cache: &mut Cache) -> ([Kinematics; MAX_ASM], [ChassisEnds; MAX_ASM], [Vector3<f64>; MAX_PICKUPS], [Vector3<f64>; MAX_PICKUPS]) {
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        self.flex.deform(&x[MQ..MQ + MAX_FLEX], &x[MQD..MQD + MAX_FLEX], &mut ppos, &mut pvel);
        let ends: [ChassisEnds; MAX_ASM] = std::array::from_fn(|a| self.ends(a, &ppos, &pvel, inp_rack));
        let mut kins: [Kinematics; MAX_ASM] = std::array::from_fn(|a| {
            if a >= self.n_asm || self.twist_half(a) {
                return Kinematics::empty();
            }
            let (s, sd) = self.coords(a, x);
            self.asm[a].kinematics(&ends[a], &s, &sd, &mut cache.poses[a])
        });
        if let Some(tp) = &self.twist {
            let [l, r] = tp.asm;
            let (wl, wr) = (self.asm_wheels[l][0], self.asm_wheels[r][0]);
            let (k, m) = tp.kinematics(
                [&self.asm[l], &self.asm[r]],
                [&ends[l], &ends[r]],
                [x[S + wl], x[S + wr]],
                [x[SD + wl], x[SD + wr]],
                &mut cache.phi,
            );
            kins[l] = k[0];
            kins[r] = k[1];
            cache.pair = m;
        }
        (kins, ends, ppos, pvel)
    }

    /// The steering knuckles of each axle that has them, with its assembly as in `kins` and
    /// the pickups as in `ppos`, `pvel`. Err (the assembly's name) where a rod does not reach.
    fn knuckles(
        &self,
        kins: &[Kinematics; MAX_ASM],
        ppos: &[Vector3<f64>; MAX_PICKUPS],
        pvel: &[Vector3<f64>; MAX_PICKUPS],
        rack: (f64, f64),
    ) -> Result<[Option<KnuckleMotion>; 2], &'static str> {
        let mut out = [None; 2];
        for (o, pair) in out.iter_mut().zip(&self.knuckles) {
            if let Some(n) = pair {
                let m = n.motion(&kins[n.asm], ppos[n.pickup], pvel[n.pickup], rack);
                *o = Some(m.ok_or(self.asm_names[n.asm])?);
            }
        }
        Ok(out)
    }

    /// Whether assembly `a` is a half of the twist-beam axle.
    fn twist_half(&self, a: usize) -> bool {
        self.twist.as_ref().is_some_and(|t| t.asm.contains(&a))
    }

    /// The nearest distance within `lim` along the horizontal direction `u` from `pw` at
    /// which the ground (the level of `pw`) falls under the point: stepping out from
    /// `lim / 2^FACE_STEPS`, doubling, then bisected (`FACE_BISECT` steps) between the last
    /// step still in the ground and the first out of it. `None` if the ground is over the
    /// point all the way to `lim`.
    fn crossing(&self, pw: &Vector3<f64>, u: [f64; 2], lim: f64) -> Option<f64> {
        let under = |d: f64| {
            self.terrain
                .height_near(pw.x + d * u[0], pw.z + d * u[1], pw.y)
                < pw.y
        };
        let (mut lo, mut hi) = (0.0, lim / (1 << FACE_STEPS) as f64);
        while !under(hi) {
            if hi >= lim {
                return None;
            }
            lo = hi;
            hi = (2.0 * hi).min(lim);
        }
        for _ in 0..FACE_BISECT {
            let m = 0.5 * (lo + hi);
            if under(m) {
                hi = m;
            } else {
                lo = m;
            }
        }
        Some(hi)
    }

    /// A steep face beside `pw`, a body contact point or a wheel's hub, which is `pen` under
    /// the ground straight above it: the horizontal distance from the point to the face and
    /// the face's horizontal normal (x, z, pointing out of the ground). `None` on level ground or a
    /// gentle slope (no crossing within `FACE_REACH * pen`). The nearest crossing over
    /// `FACE_DIRS` directions (`Model::crossing`; each later direction only out to the
    /// nearest found so far), then the crossing in the nearer of the two directions beside
    /// it, out to 3 times the nearest (a straight face crosses the nearer of them within
    /// 1.42 times, the other within 2.62): the face is the line through the two crossings,
    /// its normal square to that line and the distance the point's to it. A face the two
    /// directions do not both reach (a corner, a short face), or whose line lies further
    /// than a straight face could, is taken square to the nearest direction.
    /// Deterministic and allocation-free; 56 to about 140 height queries, asked only for a
    /// point pressed in past its crush load and for a hub under the ground.
    fn face(&self, pw: &Vector3<f64>, pen: f64) -> Option<(f64, [f64; 2])> {
        let dir = |k: usize| {
            let a = (k % FACE_DIRS) as f64 * (std::f64::consts::TAU / FACE_DIRS as f64);
            [a.cos(), a.sin()]
        };
        let reach = FACE_REACH * pen;
        let mut best: Option<(f64, usize)> = None;
        for k in 0..FACE_DIRS {
            let lim = best.map_or(reach, |b| b.0);
            if let Some(d) = self.crossing(pw, dir(k), lim) {
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, k));
                }
            }
        }
        let (s, k) = best?;
        let lim = (3.0 * s).min(reach);
        let side = [k + FACE_DIRS - 1, k + 1]
            .into_iter()
            .filter_map(|j| self.crossing(pw, dir(j), lim).map(|d| (d, j)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let u = dir(k);
        let Some((s2, j)) = side else {
            return Some((s, u));
        };
        let v = dir(j);
        let (p, q) = ([s * u[0], s * u[1]], [s2 * v[0], s2 * v[1]]);
        let t = [q[0] - p[0], q[1] - p[1]];
        let l = t[0].hypot(t[1]);
        if l < 1e-12 {
            return Some((s, u));
        }
        // (square to the line through the crossings, pointing away from the point)
        let mut n = [t[1] / l, -t[0] / l];
        let mut d = n[0] * p[0] + n[1] * p[1];
        if d < 0.0 {
            n = [-n[0], -n[1]];
            d = -d;
        }
        // (a straight face lies between cos 22.5 = 0.92 and 1 times the nearest crossing
        // from the point; outside that, with 2 % for the bisection, not one face)
        if !(0.9 * s..=1.02 * s).contains(&d) {
            return Some((s, u));
        }
        Some((d.min(s), n))
    }

    /// State derivative. Err (and `dx` zeroed) where the model has no answer: a
    /// non-finite state, a linkage beyond its kinematic limit, a singular force balance.
    #[allow(clippy::too_many_lines)]
    fn eval(&self, x: &State, inp: &Inputs, cache: &mut Cache, dx: &mut State, out: Option<&mut EvalOut>) -> Result<(), Fault> {
        if !x.iter().all(|v| v.is_finite()) || !inp.ext_force.iter().chain(inp.ext_moment.iter()).all(|v| v.is_finite()) {
            dx.fill(0.0);
            return Err(Fault::NonFinite);
        }
        let p = &self.p;
        let g = p.gravity;
        let pos = Vector3::new(x[P], x[P + 1], x[P + 2]);
        let quat = UnitQuaternion::from_quaternion(Quaternion::new(x[Q], x[Q + 1], x[Q + 2], x[Q + 3]));
        let rot = quat.to_rotation_matrix().into_inner();
        let rot_t = rot.transpose();
        let vel = Vector3::new(x[V], x[V + 1], x[V + 2]);
        let om = Vector3::new(x[W], x[W + 1], x[W + 2]);
        let g_c = rot_t * Vector3::new(0.0, -g, 0.0);
        let r_cg = self.r_cg;

        let rack = self.rack_motion(x, inp);
        let (kins, ends, ppos, pvel) = self.kinematics(x, rack, cache);
        if let Some(a) = (0..self.n_asm).find(|&a| !kins[a].ok) {
            dx.fill(0.0);
            return Err(Fault::Linkage(self.asm_names[a]));
        }
        let knuckles = match self.knuckles(&kins, &ppos, &pvel, (rack.0, rack.1)) {
            Ok(n) => n,
            Err(name) => {
                dx.fill(0.0);
                return Err(Fault::Linkage(name));
            }
        };

        // Chassis wrench accumulators (about sprung CG, chassis axes) and pickup forces.
        let mut fc = g_c * self.m_s;
        let mut mc = Vector3::zeros();
        let mut node_f = [Vector3::zeros(); MAX_PICKUPS];
        let mut asm_w = [Vector6::<f64>::zeros(); MAX_ASM];
        for a in 0..self.n_asm {
            let f = g_c * self.asm[a].mass;
            asm_w[a].fixed_rows_mut::<3>(0).copy_from(&f);
            // Assembly gyroscopic moment.
            let wa = om + kins[a].w;
            let ia = self.asm[a].inertia_at(&kins[a]);
            let gyro = wa.cross(&(ia * wa));
            let mut m = asm_w[a].fixed_rows::<3>(3).into_owned();
            m -= gyro;
            asm_w[a].fixed_rows_mut::<3>(3).copy_from(&m);
        }

        // ---- Tyres ------------------------------------------------------------------
        let up = Vector3::y();
        let mut t_spin = [0.0; 4];
        let mut rr_cap = [0.0; 4];
        let mut wheel_axis_c = [Vector3::zeros(); 4];
        let mut carrier_w = [Vector3::zeros(); 4];
        let mut tyre_f_c = [Vector3::zeros(); 4];
        let mut tyre_m_c = [Vector3::zeros(); 4];
        let mut tyre_p_c = [Vector3::zeros(); 4];
        let mut dex = [0.0; 4];
        let mut dey = [0.0; 4];
        let mut wt = [crate::car::WheelTelemetry::default(); 4];
        let mut rim_pen = [0.0; 4];
        let mut soil_rr = [0.0; 4];
        let mut soil_out = [SoilOut::default(); 4];
        // A twist-beam axle on compliant bushes: its tyres are evaluated twice, the second
        // time steered by the axle's yaw under the first pass's forces (quasi-static).
        let compliant = self.twist.as_ref().filter(|t| t.k_yaw > 0.0);
        let mut steer_c = 0.0;
        for pass in 0..if compliant.is_some() { 2 } else { 1 } {
        for w in 0..4 {
            let wd = &self.wheels[w];
            let on_axle = compliant.is_some_and(|t| t.asm.contains(&wd.asm));
            if pass == 1 && !on_axle {
                continue;
            }
            let k = &kins[wd.asm];
            let tyre = self.tyre(wd.front);
            // The wheel in its carrier: fixed in the assembly, or in a knuckle that turns in it.
            let (rw, v_rel, mut a_c, w_k) = match &knuckles[w / 2] {
                None => {
                    let rw = k.rw[wd.coord];
                    (rw, k.v + k.w.cross(&rw), k.rot * wd.axis, k.w)
                }
                Some(n) => {
                    let i = w % 2;
                    let (rw, turn) = (n.wheel[i], n.axis[i] * n.rate[i]);
                    (rw, k.v + k.w.cross(&rw) + turn.cross(&(rw - n.pin[i])), n.rot[i] * wd.axis, k.w + turn)
                }
            };
            carrier_w[w] = w_k;
            let c_c = k.pose.p + rw;
            if on_axle && pass == 1 {
                a_c = Rotation3::from_axis_angle(&Vector3::y_axis(), steer_c) * a_c;
            }
            wheel_axis_c[w] = a_c;
            let c_w = pos + rot * (c_c - r_cg);
            let v_cw = vel + rot * (om.cross(&(c_c - r_cg)) + v_rel);
            let w_abs_w = rot * (om + w_k);
            let a_w = rot * a_c;
            let spin = x[SPIN + w];
            let down = -up;
            let dproj = down - a_w * a_w.dot(&down);
            let dn = dproj.norm();
            let mut fz = 0.0;
            let mut pg = Vector3::new(c_w.x, 0.0, c_w.z);
            let mut f_w = Vector3::zeros();
            let mut m_w = Vector3::zeros();
            let mut kappa = 0.0;
            let mut alpha = 0.0;
            let mut normal = up;
            let mut touches = false;
            if dn > 1e-6 && a_w.cross(&up).norm() > 1e-6 {
                let d = dproj / dn;
                let ct = self.contact(wd.front, &c_w, &a_w, &d, inp.collapse[w]);
                let n = ct.normal;
                normal = n;
                pg = ct.point;
                let pen = ct.pen;
                let v_p = v_cw + w_abs_w.cross(&(pg - c_w));
                let ground = self.terrain.ground_near(pg.x, pg.z, pg.y);
                // On soil the tyre's flattening and the soil's sinkage share the
                // penetration of the undeformed tyre (see `soil`); the tyre's own
                // deflection takes the place of the penetration below.
                let soil_w = match ground.soil {
                    // (Behind a face there is no sinkage, as for the body's points: the
                    // soil's law is for a wheel standing on it.)
                    Some(soil) if pen > 0.0 && !ct.through_face => {
                        let fd = a_w.cross(&n).normalize();
                        let vx = v_p.dot(&fd);
                        // Drive slip, (ω r − v) / ω r, of a wheel turning faster than it
                        // travels (either direction, continuous through v = 0; 1 for a
                        // wheel spinning against the travel; faded out below the tyre's
                        // v_low of rim speed, so a locked wheel sliding has none): the
                        // slip that digs (Lyasko's relation is for driven wheels; a braked
                        // or locked wheel is given none).
                        let wr = spin * tyre.radius;
                        let slip = ((wr.abs() - vx * wr.signum()) / (wr.abs() + tyre.v_low)).clamp(0.0, 1.0) * (wr.abs() / (wr.abs() + tyre.v_low));
                        let st = SoilTyre { radius: tyre.radius, width: tyre.width, k_radial: tyre.k_radial, tread: tyre.tread_soil, speed: vx };
                        let sw = wheel_on_soil_near(&soil, &st, pen, inp.soil_rut[w], x[DUG + w].max(0.0), cache.soil_d[w]);
                        cache.soil_d[w] = sw.deflection;
                        let vt = v_p - n * v_p.dot(&n);
                        soil_out[w] = SoilOut {
                            on: true,
                            compression: sw.compression,
                            // Lyasko: total sinkage f times the compression, so the
                            // ground dug out heads for (f − 1) times it.
                            dug_target: (slip_sinkage_factor(slip) - 1.0) * sw.compression,
                            length: sw.length,
                            v_travel: vt.norm(),
                            // Rolling out of the hole: the heading speed with the same
                            // regularisation as the resistance that pays for the lift.
                            v_roll: vx * vx / (vx * vx + SOIL_V0 * SOIL_V0).sqrt(),
                            v_slip: (wr - vx).abs(),
                        };
                        Some((soil, sw))
                    }
                    Some(_) => {
                        soil_out[w].on = true;
                        soil_out[w].v_travel = Vector3::new(v_p.x, 0.0, v_p.z).norm();
                        None
                    }
                    None => None,
                };
                let (pen_d, vn_d) = match soil_w {
                    // Deflection rate: the deflection's share of the penetration rate
                    // (the secant of the two springs in series).
                    Some((_, sw)) => (sw.deflection, v_p.dot(&n) * (sw.deflection / (pen - x[DUG + w].max(0.0)).max(1e-9)).min(1.0)),
                    None => (pen, v_p.dot(&n)),
                };
                // The carcass bottoms out (rim on the ground through the sidewall) at
                // `rim.bottoming`; deeper, the rim itself bears, as a stiff sliding contact.
                let rim = &p.rim;
                // (Behind a face the wheel goes in as deep as the car does, and what bent it
                // back, `Car::collapse`, is not given back by the tyre either: left on, the
                // bottomed tyre would push with its full force all the way out, a spring over
                // the whole depth, and return the energy the suspension took in bending.
                // One set for every direction, and no spring force until the wheel is deeper
                // than it again: both as for the body's points. The stiffness, the damping, the
                // greatest force and the friction are the tyre's and the rim's, not the
                // body's crush figures: the wheel's own way of giving in, as each body
                // point has the body's.)
                let set = if ct.through_face { inp.collapse[w] } else { 0.0 };
                let pen_t = (pen_d - set).clamp(0.0, rim.bottoming);
                let mut f_rim = 0.0;
                if pen > 0.0 {
                    touches = true;
                    // (Behind a face, where the push acts at the hub: its reach towards the
                    // face less what it gives. Else the plane through the contact point,
                    // lower by what the soil gives.)
                    wt[w].road = if ct.through_face {
                        tyre.radius * (1.0 - a_w.dot(&n).powi(2)).max(0.0).sqrt() - pen_t
                    } else {
                        n.dot(&(c_w - pg)) + pen - pen_d
                    };
                    fz = (tyre.k_radial * pen_t - tyre.c_radial * vn_d).max(0.0);
                    rim_pen[w] = (pen_d - rim.bottoming).max(0.0);
                    let pr = rim_pen[w] - inp.collapse[w];
                    if pr > 0.0 {
                        f_rim = (rim.k * pr - rim.c * vn_d).clamp(0.0, rim.max);
                    }
                }
                let f = a_w.cross(&n).normalize();
                let l = f.cross(&n);
                let vx = v_p.dot(&f);
                let vy = v_p.dot(&l);
                let r_e = tyre.radius - pen_t.max(0.0) / 3.0;
                let vsx = vx - spin * r_e;
                let gamma = a_w.dot(&n).clamp(-1.0, 1.0).asin();
                let (o, mu) = match soil_w {
                    None => {
                        // (Soil without a sinkage is a bank's face or no contact: there the
                        // bottomed wheel slides as the body does, steel on that soil.)
                        let mu = match ground.soil {
                            Some(soil) if ct.through_face => soil.steel_mu,
                            // (The peak lengthways, as the tables': one share for both ways.)
                            _ => ground.mu_for(tyre.mux),
                        };
                        (tyre.transient(&TyreInput { fz, vx, vsx, vsy: vy, gamma, ex: x[EX + w], ey: x[EY + w], mu, slide: if ground.soil.is_none() { ground.slide } else { Slide::Falls } }), mu)
                    }
                    Some((_, sw)) => {
                        let ti = TyreInput { fz, vx, vsx, vsy: vy, gamma, ex: x[EX + w], ey: x[EY + w], mu: sw.friction, slide: Slide::Falls };
                        wt[w].sinkage = sw.sinkage;
                        // Compaction, plus the climb out of a hole the wheel dug while it
                        // rolls on (dug falls back by its excess over the target per
                        // contact length of travel: lift F_z × that slope).
                        let hole = (x[DUG + w].max(0.0) - soil_out[w].dug_target).max(0.0);
                        soil_rr[w] = sw.resistance + sw.fz * hole / sw.length.max(1e-3);
                        (tyre.transient_soil(&ti, &sw.shear), sw.friction)
                    }
                };
                // A wheel tilted far over (car on its side or roof) bears on its sidewall
                // and rim, where the tread model does not hold (its camber thrust and
                // aligning moment, the latter then nearly about the wheel's own axis,
                // would spin the wheel up out of nothing). There the tread forces fade
                // out into plain sliding friction against the hub's motion at the
                // contact point, which does not drive the wheel's spin. So does a wheel
                // pushed out through a face, all of it: its tread is not where the push
                // acts, at the hub, and the body's points slide there in the same way.
                let side = if ct.through_face { 1.0 } else { side_weight(gamma) };
                let vt = v_p - n * v_p.dot(&n);
                let f_slide = -vt * ((mu * side * fz + rim.mu * f_rim) / (vt.norm_squared() + SIDE_V0 * SIDE_V0).sqrt());
                dex[w] = (1.0 - side) * o.dex - side * tyre.carcass_kx * x[EX + w] / tyre.carcass_dx;
                dey[w] = (1.0 - side) * o.dey - side * tyre.carcass_ky * x[EY + w] / tyre.carcass_dy;
                kappa = o.kappa;
                alpha = o.alpha;
                // Rolling resistance is a Coulomb moment: solved below as a saturated
                // constraint torque together with the brakes (capacity f_rr Fz r_e).
                rr_cap[w] = tyre.rolling_resistance * fz * r_e;
                let f_tread = (f * o.fx + l * o.fy) * (1.0 - side);
                m_w = n * (o.mz * (1.0 - side));
                t_spin[w] = a_w.dot(&((pg - c_w).cross(&f_tread) + m_w));
                f_w = f_tread + f_slide + n * (fz + f_rim);
                if soil_rr[w] > 0.0 {
                    // The rut's resistance: the soil's pressure on the tyre's front,
                    // radial, so a force through the wheel centre against the wheel's
                    // travel (not a moment on its spin: a wheel spinning in place pushes
                    // no soil ahead). At rest the rut's front wall holds the wheel up to
                    // the same force; regularised over SOIL_V0, so a held wheel creeps
                    // slowly.
                    let f_res = f * (-soil_rr[w] * vx / (vx * vx + SOIL_V0 * SOIL_V0).sqrt());
                    f_w += f_res;
                    m_w += (c_w - pg).cross(&f_res);
                }
                fz += f_rim;
                wt[w].fx = o.fx;
                wt[w].fy = o.fy;
                wt[w].camber = wd.side * gamma;
            } else {
                // Wheel lying flat: no contact model; carcass relaxes.
                dex[w] = -tyre.carcass_kx * x[EX + w] / tyre.carcass_dx;
                dey[w] = -tyre.carcass_ky * x[EY + w] / tyre.carcass_dy;
            }
            wt[w].normal = normal;
            wt[w].carcass = [x[EX + w], x[EY + w]];
            wt[w].terrain_height = self.terrain.height_near(c_w.x, c_w.z, c_w.y);
            if !touches {
                wt[w].road = c_w.y - wt[w].terrain_height;
            }
            tyre_f_c[w] = rot_t * f_w;
            tyre_m_c[w] = rot_t * m_w;
            tyre_p_c[w] = rot_t * (pg - pos) + r_cg;
            wt[w].fz = fz;
            wt[w].kappa = kappa;
            wt[w].alpha = alpha;
            wt[w].spin_speed = spin;
            wt[w].travel = x[S + w];
            wt[w].sliding = if fz > 0.0 { tyre.sliding_fraction(kappa, alpha, wd.peak) } else { 0.0 };
            wt[w].contact = Point3::from(pg);
        }
        if let (0, Some(tp)) = (pass, compliant) {
            // The tyres' moment about the vertical through the middle of the bush line.
            let o = 0.5 * (tp.bush0[0] + tp.bush0[1]);
            let mut mz = 0.0;
            for w in (0..4).filter(|&w| tp.asm.contains(&self.wheels[w].asm)) {
                mz += (tyre_p_c[w] - o).cross(&tyre_f_c[w]).y + tyre_m_c[w].y;
            }
            steer_c = mz / tp.k_yaw;
        }
        }
        cache.steer = steer_c;

        // ---- Engine and driveline -----------------------------------------------------
        let eng = &p.engine;
        let dl = &p.driveline;
        let w_e = x[ENG];
        let manifold = x[MAN];
        let t_eng = eng.torque_blown(w_e, manifold, inp.fuel, x[TURBO + 1]);
        let blown = eng.blow(w_e, manifold, inp.fuel, x[TURBO], x[TURBO + 1]);
        let carrier = self.carrier(x);
        let w_in = inp.ratio.map(|r| r * carrier).unwrap_or(0.0);
        let auto = if dl.auto_clutch { auto_clutch_fraction(dl, w_e, w_in, inp.clutch_locked) } else { 1.0 };
        let clutch_cap = dl.clutch_capacity * auto * (1.0 - inp.clutch_pedal).clamp(0.0, 1.0) * inp.shift_factor;
        let mut demand = eng.pedal_to_manifold(inp.throttle, w_e).max(eng.idle_demand(w_e));
        if let Some(r) = inp.blip_ratio {
            let target = (r * carrier).abs().max(eng.idle_rpm * RPM_TO_RADS);
            demand = demand.max(((target - w_e) * 0.02).clamp(0.0, 1.0));
        }
        let dman = eng.manifold_rate(manifold, demand);
        let br = &p.brakes;
        let bcap: [f64; 4] = std::array::from_fn(|w| {
            let axle = w / 2;
            let pedal = if axle == 0 { inp.brake * br.front_max } else { br.rear_torque(inp.brake, 0.5 * (x[S + 2] + x[S + 3])) };
            if axle == br.handbrake_axle {
                pedal + inp.handbrake * br.handbrake_max + rr_cap[w]
            } else {
                pedal + rr_cap[w]
            }
        });
        let transfer = if inp.transfer { p.drive.transfer.as_ref() } else { None };
        // Lever out without free-wheeling hubs: the other axle's final drive and the
        // propeller shaft still turn with its wheels.
        let idle_final = transfer.is_none() && p.drive.transfer.as_ref().is_some_and(|t| !t.freewheel_hubs);
        let centre = p.drive.centre.as_ref();
        // The shaft turns with the wheels when it is coupled or the hubs are locked, and
        // always behind a centre differential.
        let shaft_on = transfer.is_some() || idle_final || centre.is_some();
        let wi = |w: usize| self.wheels[w].spin_inertia(shaft_on);
        let rot_in = RotInput {
            omega: [w_e, x[SPIN], x[SPIN + 1], x[SPIN + 2], x[SPIN + 3]],
            inertia: [eng.inertia, wi(0), wi(1), wi(2), wi(3)],
            torque: [t_eng, t_spin[0], t_spin[1], t_spin[2], t_spin[3]],
            ratio: inp.ratio,
            clutch_capacity: clutch_cap,
            driven_axle: self.driven_axle,
            diff: p.drive.drive.diff,
            coupled: transfer.map(|t| (t.drive.diff, t.ratio)),
            centre: centre.map(|c| CentreInput { diff: c.drive.diff, driven_share: c.driven_share, viscous: c.viscous }),
            idle_final,
            lsd_preload: dl.lsd_preload,
            lsd_ramp: dl.lsd_ramp,
            lsd_ramp_coast: dl.lsd_ramp_coast,
            lsd_viscous: dl.lsd_viscous,
            lsd_viscous_max: dl.lsd_viscous_max,
            brake_capacity: bcap,
            tau: dl.constraint_tau,
            efficiency: inp.efficiency,
            spin_loss: dl.spin_loss,
        };
        let ro = solve_rotation(&rot_in);
        // Reactions: engine unit (with gearbox and transfer) on the body; each final drive
        // housing (input-shaft torque about its axis less the half-shaft torques) on the
        // body or, in a live axle, on the axle.
        let e_crank = p.drive.crank_axis;
        let tau_in = -ro.clutch;
        let mut t_engine_unit = e_crank * (-t_eng + (1.0 - inp.gbox_ratio) * tau_in);
        // Input-shaft torques of the driven and the coupled final drive.
        let mut t_in = [inp.gbox_ratio * tau_in, 0.0];
        // What takes the other axle's torque: (ratio of its carrier's torque to `coupling`,
        // its own final drive, the propeller shaft's axis).
        let take_off = match (transfer, centre) {
            (Some(t), _) => Some((t.ratio, t.final_drive, t.input_axis)),
            (None, Some(c)) => Some((1.0, c.final_drive, c.input_axis)),
            (None, None) => None,
        };
        if let Some((other_ratio, other_final, input_axis)) = take_off {
            // The take-off adds `coupling` to the driven carrier, through the driven final
            // drive from the gearbox output; the propeller shaft carries the coupled
            // carrier's torque (−ratio × coupling) divided by the coupled final drive's own
            // ratio. The take-off gearing between the two is in the engine unit.
            let tc_out = ro.coupling / dl.final_drive;
            let tc_prop = other_ratio * ro.coupling / other_final;
            t_in[0] += tc_out;
            t_in[1] = -tc_prop;
            t_engine_unit += input_axis * tc_prop - e_crank * tc_out;
        }
        let mut t_diff = [Vector3::zeros(); 2];
        let mut t_body = t_engine_unit;
        for (i, f) in self.finals.iter().enumerate() {
            let Some(f) = f else { continue };
            if i == 1 && !shaft_on {
                continue;
            }
            let (wl, wr) = (2 * f.axle, 2 * f.axle + 1);
            t_diff[i] = f.axis * t_in[i] - wheel_axis_c[wl] * ro.halfshaft[wl] - wheel_axis_c[wr] * ro.halfshaft[wr];
            if let Some(r) = f.hub {
                // Hub reduction gears: the half shaft turns the other way and carries the
                // wheel's torque over the ratio; the gear case on the unsprung assembly
                // reacts the wheel's torque times (1 + 1/ratio), against the wheel's
                // sense, and the final drive's housing the rest (the sum is unchanged).
                for w in [wl, wr] {
                    let t_case = wheel_axis_c[w] * (ro.halfshaft[w] * (1.0 + 1.0 / r));
                    t_diff[i] += t_case;
                    let aw = &mut asm_w[self.wheels[w].asm];
                    let m0 = aw.fixed_rows::<3>(3) - t_case;
                    aw.fixed_rows_mut::<3>(3).copy_from(&m0);
                }
            }
            match f.reaction {
                Reaction::Body(_) => t_body = t_body + t_diff[i],
                Reaction::Axle(a) => {
                    let m0 = asm_w[a].fixed_rows::<3>(3) + t_diff[i];
                    asm_w[a].fixed_rows_mut::<3>(3).copy_from(&m0);
                }
            }
        }
        let gyro_e = -om.cross(&(e_crank * (eng.inertia * w_e)));
        mc += t_body + gyro_e;
        self.engine_set.distribute(&Vector3::zeros(), &t_engine_unit, &r_cg, &mut node_f);
        for (i, f) in self.finals.iter().enumerate() {
            if let Some(FinalInst { reaction: Reaction::Body(set), .. }) = f {
                if i == 0 || shaft_on {
                    set.distribute(&Vector3::zeros(), &t_diff[i], &r_cg, &mut node_f);
                }
            }
        }

        // ---- Tyre, brake and spin reactions on the assemblies --------------------------
        let mut pin_moment = [0.0; 4];
        for w in 0..4 {
            let wd = &self.wheels[w];
            let k = &kins[wd.asm];
            let a_c = wheel_axis_c[w];
            let arm = tyre_p_c[w] - k.pose.p;
            let wa = om + carrier_w[w];
            let m = arm.cross(&tyre_f_c[w]) + tyre_m_c[w] - a_c * (t_spin[w] + ro.brake[w])
                - wa.cross(&a_c) * (wd.spin_inertia(shaft_on) * x[SPIN + w]);
            let aw = &mut asm_w[wd.asm];
            let f0 = aw.fixed_rows::<3>(0) + tyre_f_c[w];
            let m0 = aw.fixed_rows::<3>(3) + m;
            aw.fixed_rows_mut::<3>(0).copy_from(&f0);
            aw.fixed_rows_mut::<3>(3).copy_from(&m0);
            if let Some(n) = &knuckles[w / 2] {
                // What the same loads turn the knuckle with about its pin, and the half
                // shaft's joint if the axle is driven.
                let i = w % 2;
                let mut about = n.axis[i].dot(&(m - n.pin[i].cross(&tyre_f_c[w])));
                if self.finals.iter().flatten().any(|f| f.axle == w / 2) {
                    about += n.shaft_moment(i, &a_c, &(k.rot * -Vector3::z()), ro.halfshaft[w]);
                }
                pin_moment[w] = about;
            }
        }

        // ---- Coil-overs ---------------------------------------------------------------
        let add_asm = |w: &mut Vector6<f64>, f: Vector3<f64>, r: Vector3<f64>| {
            let m = r.cross(&f);
            for i in 0..3 {
                w[i] += f[i];
                w[3 + i] += m[i];
            }
        };
        // ---- Steering knuckles: the drag link between the axle and the frame -------------
        let mut rack_force = 0.0;
        for (axle, (pair, n)) in self.knuckles.iter().zip(&knuckles).enumerate() {
            let (Some(pair), Some(n)) = (pair, n) else { continue };
            let (f, on_arm) = pair.drag_link(n, [pin_moment[2 * axle], pin_moment[2 * axle + 1]]);
            add_asm(&mut asm_w[pair.asm], f, n.drag);
            fc -= f;
            mc += (n.ball - r_cg).cross(&-f);
            node_f[pair.pickup] -= f;
            if axle == 0 {
                rack_force += on_arm;
            }
        }
        let mut coil_len = [0.0; MAX_SPRINGS];
        for (i, sp) in self.springs[..self.n_springs].iter().enumerate() {
            let k = &kins[sp.asm];
            let br = k.rot * sp.body;
            let pt = k.pose.p + br;
            let (top, top_v) = sp.top(&ppos, &pvel);
            if let UnitLaw::Torsion { rate, axis } = sp.law {
                // Torsion bar: the force square to the arm at its point; the body takes
                // the opposite force at the same point (see `UnitLaw::Torsion`), the frame
                // at the arm's pivot node.
                let (len, e, rn) = sp.torsion(pt, top, axis);
                let f = rate * (sp.free_length - len) / (sp.r0.norm() * rn);
                coil_len[i] = len;
                add_asm(&mut asm_w[sp.asm], e * f, br);
                fc -= e * f;
                mc += (pt - r_cg).cross(&(-e * f));
                node_f[sp.pickup] -= e * f;
                continue;
            }
            let d = pt - top;
            let len = d.norm();
            let e = d / len;
            let ldot = e.dot(&(k.v + k.w.cross(&br) - top_v));
            let f = match sp.law {
                UnitLaw::CoilOver => p.coilover(sp.axle).force(sp.free_length, sp.design_length, len, ldot),
                UnitLaw::Damper => p.coilover(sp.axle).damper_force(sp.design_length, len, ldot),
                UnitLaw::DamperBare => p.coilover(sp.axle).damping_force(ldot),
                UnitLaw::Stops => p.coilover(sp.axle).stops_force(sp.design_length, len),
                UnitLaw::Leaf { rate, friction, v0 } => {
                    // Inter-leaf friction: Coulomb, proportional to the leaf's load,
                    // regularised over v0 (it only ever opposes the motion).
                    let fs = rate * (sp.free_length - len);
                    fs - friction * fs.abs() * ldot / (ldot * ldot + v0 * v0).sqrt()
                }
                UnitLaw::Spring => p.coilover(sp.axle).spring_force(sp.free_length, len),
                UnitLaw::Torsion { .. } => unreachable!("handled above"),
            };
            coil_len[i] = len;
            add_asm(&mut asm_w[sp.asm], e * f, br);
            fc -= e * f;
            match sp.second {
                None => {
                    mc += (top - r_cg).cross(&(-e * f));
                    node_f[sp.pickup] -= e * f;
                }
                Some((p2, w)) => {
                    // The force acts along the line through the virtual top (above the
                    // weighted point of the two nodes): its moment on the body is taken
                    // there, so action and reaction share one line (energy conserving);
                    // the frame nodes get the force split by the lever weights, without
                    // the small couple of the virtual lever.
                    let (f1, f2) = (e * (f * (1.0 - w)), e * (f * w));
                    mc += (top - r_cg).cross(&(-e * f));
                    node_f[sp.pickup] -= f1;
                    node_f[p2] -= f2;
                }
            }
        }
        // Anti-roll bars: ideal torsion elements on wheel-centre travel difference.
        for arb in self.arbs.iter().flatten() {
            let (l, r) = (&self.wheels[2 * arb.axle], &self.wheels[2 * arb.axle + 1]);
            if let Some((pts, y0, k)) = arb.own {
                // The kind's own coupling: vertical forces at its two points, from their
                // vertical travel difference.
                let rl = kins[l.asm].rot * pts[0];
                let rr = kins[r.asm].rot * pts[1];
                let (pl, pr) = (kins[l.asm].pose.p + rl, kins[r.asm].pose.p + rr);
                let fl = -up * (k * ((pl.y - y0[0]) - (pr.y - y0[1])));
                add_asm(&mut asm_w[l.asm], fl, rl);
                add_asm(&mut asm_w[r.asm], -fl, rr);
                let m = (pl - r_cg).cross(&(-fl)) + (pr - r_cg).cross(&fl);
                mc += m;
                arb.set.distribute(&Vector3::zeros(), &m, &r_cg, &mut node_f);
                continue;
            }
            let farb = p.arb(arb.axle) * (x[S + 2 * arb.axle] - x[S + 2 * arb.axle + 1]);
            let fl = -up * farb;
            let rw0 = kins[l.asm].rw[l.coord];
            let rw1 = kins[r.asm].rw[r.coord];
            add_asm(&mut asm_w[l.asm], fl, rw0);
            add_asm(&mut asm_w[r.asm], -fl, rw1);
            let c0 = kins[l.asm].pose.p + rw0;
            let c1 = kins[r.asm].pose.p + rw1;
            let m = (c0 - r_cg).cross(&(-fl)) + (c1 - r_cg).cross(&fl);
            mc += m;
            arb.set.distribute(&Vector3::zeros(), &m, &r_cg, &mut node_f);
        }

        // ---- Underbody contact: frame nodes as penalty points against the terrain -------
        // Within its crush load (`BodyContact::max` / `k`) a point is pushed straight up by
        // its depth under the ground straight above it. Past it, beside a steep face of the
        // height field (a kerb's side, a wall's face with its top felt as ground, a steep
        // bank: `Model::face`), the point has gone into the face, not under the ground on
        // top of it: it is pushed back out across the face, along the normal of a plane
        // through the ground straight above and the face found beside it, by its depth
        // across that plane, with the damping and friction taken along and across that
        // normal. (Pushed straight up by the face's height instead, a car's nose pressed
        // a few centimetres into a 3.7 m wall felt 20 kN per point upward, and cars driven
        // into it at 6-22 m/s were thrown 2-48 m up.) From the crush load's depth to twice
        // it the push turns from straight up to across the face in proportion (direction
        // and depth alike), so the force does not jump from about 20 kN up to a few kN
        // sideways as a point passes the crush load's depth beside a kerb; the width of
        // that blend is a choice. What a point keeps as a dent (`under_set`) is its depth
        // along that same normal (straight down on level ground), and is taken off its
        // depth along whatever normal it meets next (one set per point for every
        // direction: a simplification). Straight up within the crush load, on any slope,
        // is not physics but the regression's constraint: the roadster's sill grazes the
        // corner of a chamfered block in its rough course 0.2-2 mm deep, and pushed along
        // the face's normal there its trace changed.
        let bc = &p.body.contact;
        let mut under_fn = 0.0;
        let mut under_pen = [0.0; MAX_UNDER];
        let record = out.is_some();
        for (i, &(idx, off)) in self.under[..self.n_under].iter().enumerate() {
            let rc = ppos[idx] + off;
            let pw = pos + rot * (rc - r_cg);
            let h = self.terrain.height_near(pw.x, pw.z, pw.y);
            let pen = h - pw.y;
            if pen <= 0.0 {
                continue;
            }
            let vw = vel + rot * (om.cross(&(rc - r_cg)) + pvel[idx]);
            // Past the crush load: beside a steep face, the depth across it and its normal,
            // blended in from straight up over the next crush load's depth.
            let p0 = bc.max / bc.k;
            let across = if pen > p0 {
                self.face(&pw, pen).map(|(s, u)| {
                    let l = pen.hypot(s);
                    let (d, n) = (
                        pen * s / l,
                        Vector3::new(pen * u[0] / l, s / l, pen * u[1] / l),
                    );
                    let w = ((pen - p0) / p0).min(1.0);
                    let nb = (Vector3::y() * (1.0 - w) + n * w).normalize();
                    (pen * (1.0 - w) + d * w, nb)
                })
            } else {
                None
            };
            // (a dent only past the crush load, only while the point goes into the
            // surface: the step's recorded evaluation only)
            if record && pen > bc.max / bc.k {
                let (d, n) = across.unwrap_or((pen, Vector3::y()));
                if vw.dot(&n) < 0.0 {
                    under_pen[i] = d;
                }
            }
            // On soil the floor slides with steel's friction on that soil.
            let mu = match self.terrain.ground_near(pw.x, pw.z, pw.y).soil {
                Some(soil) => soil.steel_mu,
                None => bc.mu,
            };
            let (f_n, f_world) = if let Some((d, n)) = across {
                let pen = d - inp.under_set[i];
                if pen <= 0.0 {
                    continue;
                }
                let vn = vw.dot(&n);
                let f_n = (bc.k * pen - bc.c * vn).clamp(0.0, bc.max);
                let vt = vw - n * vn;
                let ft = -vt * (mu * f_n / (vt.norm_squared() + bc.v0 * bc.v0).sqrt());
                (f_n, n * f_n + ft)
            } else {
                let pen = pen - inp.under_set[i];
                if pen <= 0.0 {
                    continue;
                }
                let f_n = (bc.k * pen - bc.c * vw.y).clamp(0.0, bc.max);
                let vh = Vector3::new(vw.x, 0.0, vw.z);
                let ft = -vh * (mu * f_n / (vh.norm_squared() + bc.v0 * bc.v0).sqrt());
                (f_n, Vector3::new(ft.x, f_n, ft.z))
            };
            let f_c = rot_t * f_world;
            fc += f_c;
            mc += (rc - r_cg).cross(&f_c);
            node_f[idx] += f_c;
            under_fn += f_n;
        }

        // ---- Aero and external forces (rigid body only) -------------------------------
        let a = &p.aero;
        let q_dyn = 0.5 * a.rho;
        let drag_w = -vel * (q_dyn * a.cda * vel.norm());
        let drag_c = rot_t * drag_w;
        fc += drag_c;
        mc += (a.centre_of_pressure - r_cg).cross(&drag_c);
        let vx_body = (rot_t * vel).x;
        let lift = q_dyn * vx_body * vx_body;
        for (cla, xa) in [(a.cla_front, p.wheelbase / 2.0), (a.cla_rear, -p.wheelbase / 2.0)] {
            let f = up * (cla * lift);
            let pt = Vector3::new(xa, a.centre_of_pressure.y, 0.0);
            fc += f;
            mc += (pt - r_cg).cross(&f);
        }
        let ef = rot_t * inp.ext_force;
        let em = rot_t * (inp.ext_moment - pos.cross(&inp.ext_force));
        fc += ef;
        mc += em;

        // ---- Twist beam's torsion: equal and opposite torques on its halves --------------
        if let (Some(tp), Some(pm)) = (&self.twist, &cache.pair) {
            let tw = tp.torsion_wrenches(pm.phi);
            asm_w[tp.asm[0]] += tw[0];
            asm_w[tp.asm[1]] += tw[1];
        }

        // ---- Assembly force solves and the coupled chassis equation --------------------
        // With struts a second pass adds their sliding friction, from the side loads of
        // the first (one fixed-point step: the friction is a few per cent of the side
        // load, so its own effect on the side load is left out).
        let mut dyns = [crate::suspension::AssemblyDynamics { x0: Vector6::zeros(), x1: Matrix6::zeros() }; MAX_ASM];
        let n_pass = if self.struts[..self.n_asm].iter().any(|s| s.is_some()) { 2 } else { 1 };
        let mut acc = Vector6::zeros();
        for pass in 0..n_pass {
            if pass == 1 {
                for a in 0..self.n_asm {
                    let Some(st) = &self.struts[a] else { continue };
                    let k = &kins[a];
                    let xs = dyns[a].x0 + dyns[a].x1 * acc;
                    let [r0, r1] = st.rows;
                    let side = (xs[r0] * xs[r0] + xs[r1] * xs[r1]).sqrt();
                    let axis = k.rot * st.axis;
                    let top = ends[a].pos[r0];
                    let rc = top - k.pose.p;
                    let a0 = self.asm[a].links[r0].line.map(|l| l.point).unwrap_or_default();
                    // Stroke from design (positive in bump: the tube slides up the rod) and
                    // sliding speed of the tube relative to the top mount.
                    let stroke = (k.pose.p + k.rot * a0 - top).dot(&axis);
                    let vs = (k.v + k.w.cross(&rc) - ends[a].vel[r0]).dot(&axis);
                    let ga = (st.top_to_guide - stroke).max(0.01);
                    let gb = (st.guide_to_piston + stroke).max(0.01);
                    let normal = side * ((ga + gb) / gb + ga / gb);
                    let ff = axis * (-st.mu * normal * vs / (vs * vs + st.v0 * st.v0).sqrt());
                    add_asm(&mut asm_w[a], ff, rc);
                    fc -= ff;
                    mc += (top - r_cg).cross(&(-ff));
                    node_f[self.asm[a].links[r0].pickup] -= ff;
                }
            }
            let mut g_l1 = Matrix6::zeros();
            let mut g_l0 = Vector6::zeros();
            for a in 0..self.n_asm {
                let def = &self.asm[a];
                let k = &kins[a];
                if let Some(tp) = self.twist.as_ref().filter(|t| t.asm.contains(&a)) {
                    // Both halves together, at the first.
                    let [l, r] = tp.asm;
                    if a == l {
                        let pm = cache.pair.as_ref().expect("twist-beam motion");
                        let Some(d) = tp.dynamics([&self.asm[l], &self.asm[r]], [&kins[l], &kins[r]], pm, [asm_w[l], asm_w[r]], om, r_cg) else {
                            dx.fill(0.0);
                            return Err(Fault::Singular);
                        };
                        dyns[l] = d[0];
                        dyns[r] = d[1];
                    }
                } else {
                    let motion = ChassisMotion { omega: om, r_cg: k.pose.p - r_cg };
                    let Some(d) = assembly_dynamics(def, k, &ends[a], &motion, &asm_w[a]) else {
                        dx.fill(0.0);
                        return Err(Fault::Singular);
                    };
                    dyns[a] = d;
                }
                for l in 0..def.n_links {
                    let u = k.u[l];
                    let m = (ends[a].pos[l] - r_cg).cross(&u);
                    let gcol = Vector6::new(u.x, u.y, u.z, m.x, m.y, m.z);
                    g_l0 += gcol * dyns[a].x0[l];
                    g_l1 += gcol * dyns[a].x1.row(l);
                }
            }
            let mut mcm = Matrix6::zeros();
            mcm.fixed_view_mut::<3, 3>(0, 0).copy_from(&(Matrix3::identity() * self.m_s));
            mcm.fixed_view_mut::<3, 3>(3, 3).copy_from(&self.i_s);
            let gyro = om.cross(&(self.i_s * om));
            let rhs = Vector6::new(fc.x, fc.y, fc.z, mc.x - gyro.x, mc.y - gyro.y, mc.z - gyro.z) + g_l0;
            let Some(a) = (mcm - g_l1).lu().solve(&rhs) else {
                dx.fill(0.0);
                return Err(Fault::Singular);
            };
            acc = a;
        }
        let a_cg = Vector3::new(acc[0], acc[1], acc[2]);
        let alpha = Vector3::new(acc[3], acc[4], acc[5]);

        let mut sdd = [0.0; 4];
        for a in 0..self.n_asm {
            let def = &self.asm[a];
            let xs = dyns[a].x0 + dyns[a].x1 * acc;
            for l in 0..def.n_links {
                let f = kins[a].u[l] * xs[l];
                node_f[def.links[l].pickup] += f;
                if def.links[l].rack {
                    rack_force += f.z;
                }
            }
            for j in 0..def.n_coords {
                sdd[self.asm_wheels[a][j]] = xs[def.n_links + j];
            }
        }

        // ---- Modal equations ----------------------------------------------------------
        let mut fm = [0.0; MAX_FLEX];
        self.flex.modal_forces(&node_f, &g_c, &mut fm);
        let zeta = p.modal_damping;

        // ---- Derivatives ----------------------------------------------------------------
        dx.fill(0.0);
        dx[P..P + 3].copy_from_slice(vel.as_slice());
        let qd = quat_derivative(quat.as_ref(), &om);
        dx[Q] = qd.w;
        dx[Q + 1] = qd.i;
        dx[Q + 2] = qd.j;
        dx[Q + 3] = qd.k;
        let a_world = rot * a_cg;
        dx[V..V + 3].copy_from_slice(a_world.as_slice());
        dx[W..W + 3].copy_from_slice(alpha.as_slice());
        for i in 0..4 {
            dx[S + i] = x[SD + i];
            dx[SD + i] = sdd[i];
            dx[SPIN + i] = ro.domega[i + 1];
            dx[ANG + i] = x[SPIN + i];
            dx[EX + i] = dex[i];
            dx[EY + i] = dey[i];
        }
        dx[RACK] = rack.1;
        dx[ENG] = ro.domega[0];
        dx[MAN] = dman;
        (dx[TURBO], dx[TURBO + 1]) = blown.map_or((0.0, 0.0), |b| (b.rotor, b.pressure));
        for m in 0..self.flex.n_modes {
            let w = self.flex.omega[m];
            dx[MQ + m] = x[MQD + m];
            dx[MQD + m] = fm[m] - 2.0 * zeta * w * x[MQD + m] - w * w * x[MQ + m];
        }

        // The ground dug out under each wheel (`soil::dig_rate`), integrated with the
        // rest of the state, so the ground under a wheel never moves in a jump.
        for (w, so) in soil_out.iter().enumerate() {
            dx[DUG + w] = if so.on { dig_rate(x[DUG + w], so.dug_target, so.v_slip, so.v_roll, so.length) } else { 0.0 };
        }

        if let Some(o) = out {
            o.rim_pen = rim_pen;
            o.under_pen = under_pen;
            o.soil = soil_out;
            o.reactions = [t_engine_unit, t_diff[0], t_diff[1]];
            o.t_in = t_in;
            o.halfshaft = ro.halfshaft;
            o.rotating[0] = e_crank * (t_eng + ro.clutch);
            for w in 0..4 {
                o.rotating[w + 1] = wheel_axis_c[w] * ro.halfshaft[w];
            }
            o.tele.transfer_torque = ro.coupling;
            o.tele.viscous_torque = ro.viscous;
            o.tele.halfshaft = ro.halfshaft;
            let t = &mut o.tele;
            let spec = (a_cg - g_c) / g;
            t.speed = (rot_t * vel).x;
            t.rpm = w_e / RPM_TO_RADS;
            t.throttle_actual = manifold;
            t.engine_torque = t_eng;
            t.boost = x[TURBO + 1];
            t.turbo_rpm = x[TURBO] / RPM_TO_RADS;
            t.long_g = spec.x;
            t.vert_g = spec.y;
            t.lat_g = spec.z;
            t.yaw_rate = om.y;
            t.wheels = wt;
            t.rack_torque = p.steering.felt_torque(rack_force * p.steering.rack_per_rad);
            t.rack = knuckles[0].map_or(x[RACK], |n| n.way);
            t.rack_past_stop = x[RACK] - t.rack;
            t.n_modes = self.flex.n_modes;
            let mut twist = 0.0;
            for m in 0..MAX_FLEX {
                t.modal[m] = x[MQ + m];
                twist += self.twist_coef[m] * x[MQ + m];
            }
            t.frame_twist_deg = twist;
            t.clutch_slip = ro.clutch_slip / RPM_TO_RADS;
            t.clutch_torque = -ro.clutch;
            t.lsd_torque = ro.lsd[self.driven_axle];
            t.underbody_force = under_fn;
            let head = |a: &Vector3<f64>| {
                let f = a.cross(&up);
                (-f.z).atan2(f.x)
            };
            t.road_wheel_angle = 0.5 * (head(&wheel_axis_c[0]) + head(&wheel_axis_c[1]));
            for (i, sp) in self.springs[..4].iter().enumerate() {
                t.coil_defl[i] = sp.design_length - coil_len[i];
            }
        }
        if !dx.iter().all(|v| v.is_finite()) {
            dx.fill(0.0);
            return Err(Fault::NonFinite);
        }
        Ok(())
    }
}

/// Wheel `w`'s centre (chassis frame) and what carries it, turned from design: its assembly,
/// or the knuckle that turns in it.
fn carrier_pose(k: &Kinematics, wd: &WheelDef, w: usize, knuckles: &[Option<KnuckleMotion>; 2]) -> (Vector3<f64>, UnitQuaternion<f64>) {
    match &knuckles[w / 2] {
        None => (k.pose.p + k.rw[wd.coord], k.pose.q),
        Some(n) => (k.pose.p + n.wheel[w % 2], UnitQuaternion::from_matrix(&n.rot[w % 2])),
    }
}

/// Why `Car::step` refused a step. The car keeps the state it had before that step and
/// stays frozen there (further steps do nothing) until it is reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A suspension linkage has no regular pose (travel beyond its kinematic limit); the
    /// assembly's name ("front left", "rear", ...).
    Linkage(&'static str),
    /// A singular force balance (assembly or chassis equation).
    Singular,
    /// A non-finite value in the state, the applied forces or the state derivative.
    NonFinite,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Linkage(a) => write!(f, "suspension linkage {a} beyond its kinematic limit"),
            Fault::Singular => write!(f, "singular force balance"),
            Fault::NonFinite => write!(f, "non-finite state"),
        }
    }
}

/// The car. `step` is the only mutator of the physical state. A copy is a car of its own, and goes on exactly as the
/// one it was copied from (the ground, which no car changes, is shared).
#[derive(Clone)]
pub struct Car {
    model: Box<Model>,
    x: State,
    cache: Cache,
    gearbox: Gearbox,
    ext_force: Vector3<f64>,
    ext_moment: Vector3<f64>,
    telemetry: Telemetry,
    time: f64,
    rest: State,
    rest_cache: Cache,
    info: CarInfo,
    /// Set when a step was refused (see `Fault`); cleared by a reset.
    fault: Option<Fault>,
    /// Permanent set of each wheel's suspension from overloads through the rim [m]
    /// (see `Rim::max`); cleared when the car is reset.
    collapse: [f64; 4],
    /// Permanent crush of each body contact point from ground loads above
    /// `BodyContact::max` [m]; cleared when the car is reset.
    under_set: [f64; MAX_UNDER],
    /// Each wheel's rut on soil [m] (see `soil`).
    soil_rut: [f64; 4],
    /// Lever of the part-time transfer (if the car has one).
    transfer: TransferPlace,
}

/// How long a car with someone put aboard (`FrameDef::aboard`) settles with its brakes off,
/// in periods of its slower axle's ride frequency. Its springs have to move by the whole sag,
/// and with the brakes on the wheels of trailing arms hold part of it back until they are let
/// go. Two motions have to die out:
/// - the ride itself: n periods leave e^(-2π ζ n); at a damping ratio of 0.2 (the low end of
///   the cars' figures) 0.05 % after 6;
/// - the creep against the springs' and struts' dry friction, which is viscous below its
///   regularisation speed v0: friction μ W against a spring k gives the time constant
///   μ W / (v0 k) = μ g / (v0 ω²), ω the ride's. Slowest in the city car's front leaf (μ
///   0.06, v0 0.01 m/s, about 1.4 Hz): 0.75 s, about one period, so 6 periods leave about
///   0.3 % (of the few millimetres that are left when the brakes are let go).
///
/// Chosen from these two estimates; `tests/occupants.rs` measures what is left in every car.
const ABOARD_SETTLE_PERIODS: f64 = 6.0;
/// The longest such settling [s] (assumed: 6 periods at 0.6 Hz, about half the softest car's
/// ride frequency): keeps the build finite for a set-up with next to no spring rate.
const ABOARD_SETTLE_MAX: f64 = 10.0;

/// How long a car that still moves as it is built gets to come to a stand, and how long it has to stand, so that the
/// turning point of a swing is not taken for one [s] (assumed: some 3 ride periods, and a third of one).
const STILL_WITHIN: f64 = 3.0;
const STILL_FOR: f64 = 0.3;

impl Car {
    /// Build the FEM frame, its modes, the suspension and drivetrain, set the spring
    /// perches for design ride height, and settle the car at rest on the ground. The
    /// perches are set without what is put aboard afterwards (`FrameDef::aboard`, a
    /// passenger), which then loads the springs; the car then settles longer (see
    /// `ABOARD_SETTLE_PERIODS`).
    pub fn new(params: CarParams) -> Car {
        assert!(params.drive.driven_axle <= 1, "driven_axle must be 0 (front) or 1 (rear), not {}", params.drive.driven_axle);
        assert!(params.brakes.handbrake_axle <= 1, "handbrake_axle must be 0 (front) or 1 (rear), not {}", params.brakes.handbrake_axle);
        if let Some(t) = &params.drive.transfer {
            assert!(t.ratio > 0.0 && t.final_drive > 0.0 && t.shaft_inertia >= 0.0, "transfer ratios must be positive");
            let low = |l: LowRange| l.ratio > 0.0 && l.efficiency > 0.0 && l.efficiency <= 1.0;
            assert!(t.low_range.is_none_or(low), "a low range's ratio is above 0, its efficiency above 0 and at most 1");
        }
        if let Some(why) = params.drive.fault(params.driveline.crash_box.is_some()) {
            panic!("drive: {why}");
        }
        let frame = FrameModel::new(params.body.frame.clone(), &params.frame_params, params.n_flex.min(MAX_FLEX), params.flex_cap_hz);
        let mut flex = FlexTable::new(&frame);
        let def = &frame.def;
        let node = |name: &str| def.index(name);

        // Unsprung assemblies from the suspension kinds: front axle first, each axle left
        // before right. Their pickups are registered first, in this order.
        let mut built = Vec::new();
        {
            let mut at = Attach { frame: &frame, flex: &mut flex };
            for axle in 0..2 {
                for b in params.axle(axle).build_assemblies(axle == 0, &mut at) {
                    built.push((b, axle));
                }
            }
        }
        let n_asm = built.len();
        assert!((1..=MAX_ASM).contains(&n_asm), "a car has 1 to {MAX_ASM} unsprung assemblies");
        // Wheels: 0 FL, 1 FR, 2 RL, 3 RR, each on one coordinate of one assembly.
        let mut wheel_at = [(usize::MAX, 0usize); 4];
        let mut asm_wheels = [[0usize; MAX_COORDS]; MAX_ASM];
        let mut axle_first = [usize::MAX; 2];
        for (a, (b, axle)) in built.iter().enumerate() {
            axle_first[*axle] = axle_first[*axle].min(a);
            for c in 0..b.def.n_coords {
                let w = 2 * axle + b.sides[c] as usize;
                assert_eq!(wheel_at[w].0, usize::MAX, "wheel {w} on two assemblies");
                wheel_at[w] = (a, c);
                asm_wheels[a][c] = w;
            }
        }
        assert!(wheel_at.iter().all(|w| w.0 != usize::MAX), "every wheel needs a suspension coordinate");
        // Slots beyond `n_asm` are never used.
        let asm: [AssemblyDef; MAX_ASM] = std::array::from_fn(|a| built[a.min(n_asm - 1)].0.def.clone());
        let asm_names: [&'static str; MAX_ASM] = std::array::from_fn(|a| if a < n_asm { built[a].0.name } else { "" });
        let struts: [Option<StrutBuilt>; MAX_ASM] = std::array::from_fn(|a| if a < n_asm { built[a].0.strut } else { None });
        // A twist-beam axle: its halves (left, right) and their design axes.
        let twist = (0..2).find_map(|axle| {
            params.axle(axle).twist_beam().map(|tb| {
                let l = axle_first[axle];
                let pair = [l, l + 1];
                let bush0 = pair.map(|a| asm[a].cg0 + asm[a].links[0].body);
                let axis_h = (bush0[1] - bush0[0]).normalize();
                let sc = Vector3::new(tb.shear_centre.x, tb.shear_centre.y, 0.0);
                let axis_r = bush0.map(|b| (sc - b).normalize());
                let c = (axis_r[1] - axis_r[0]).norm();
                let half = 0.5 * (bush0[1] - bush0[0]).norm();
                let k_yaw = 2.0 * tb.bush_radial_rate * half * half;
                TwistPair { asm: pair, bush0, axis_h, axis_r, c, k_t: tb.torsion_rate, k_yaw }
            })
        });

        // Steering knuckles of a rigid axle; their pickups follow the assemblies'.
        let knuckles = [0, 1].map(|axle| {
            let a = axle_first[axle];
            params.axle(axle).build_knuckles(axle == 0, a, &asm[a], &mut Attach { frame: &frame, flex: &mut flex })
        });

        // Wheels.
        let wheel = |w: usize| {
            let (a, coord) = wheel_at[w];
            let right = w % 2 == 1;
            let front = w < 2;
            let side = if right { 1.0 } else { -1.0 };
            let axle = params.axle(w / 2);
            let (camber, toe) = (axle.static_camber_deg, axle.static_toe_in_deg);
            let rot_static = (Rotation3::from_axis_angle(&Vector3::y_axis(), side * toe.to_radians())
                * Rotation3::from_axis_angle(&Vector3::x_axis(), side * camber.to_radians()))
            .into_inner();
            let tyre = if front { &params.tyre_front } else { &params.tyre_rear };
            // The propeller shaft and the final drive it turns go with the other axle's
            // wheels (half each; see `Transfer::shaft_inertia`).
            let d = &params.drive;
            let shaft_inertia = d.transfer.as_ref().map(|t| t.shaft_inertia).or(d.centre.as_ref().map(|c| c.shaft_inertia));
            let shaft = match shaft_inertia {
                Some(i) if w / 2 != d.driven_axle => 0.5 * i,
                _ => 0.0,
            };
            let inertia = if front { params.driveline.wheel_inertia_front } else { params.driveline.wheel_inertia_rear };
            WheelDef {
                asm: a,
                coord,
                side,
                rot_static,
                axis: rot_static * -Vector3::z(),
                front,
                inertia,
                shaft,
                peak: tyre.peak_slips(tyre.fz0),
            }
        };
        let wheels = [wheel(0), wheel(1), wheel(2), wheel(3)];

        // Spring/damper units: each wheel's load-carrying unit in wheel order, then the
        // separate dampers.
        let mut mains = Vec::new();
        let mut dampers = Vec::new();
        for axle in 0..2 {
            for m in params.axle(axle).spring_mounts() {
                let a = axle_first[axle] + m.assembly;
                let n = node(&m.top);
                let pickup = flex.add(&frame, n);
                let (second, top0) = match &m.second {
                    None => (None, frame.nodes[n].coords),
                    Some(name) => {
                        let n2 = node(name);
                        let p2 = flex.add(&frame, n2);
                        let w = if m.lever_z {
                            let (z1, z2) = (frame.nodes[n].z, frame.nodes[n2].z);
                            (z1 - m.body.z) / (z1 - z2)
                        } else {
                            let (x1, x2) = (frame.nodes[n].x, frame.nodes[n2].x);
                            (x1 - m.body.x) / (x1 - x2)
                        };
                        (Some((p2, w)), frame.nodes[n].coords * (1.0 - w) + frame.nodes[n2].coords * w + m.offset)
                    }
                };
                // A torsion unit's arm at design, square to its axis; its length is the arc
                // from design (0 there).
                let (design_length, r0) = match m.law {
                    UnitLaw::Torsion { axis, .. } => {
                        let r = m.body - top0;
                        (0.0, r - axis * axis.dot(&r))
                    }
                    _ => ((m.body - top0).norm(), Vector3::zeros()),
                };
                let w = 2 * axle + m.right as usize;
                assert_eq!(wheel_at[w].0, a, "spring of wheel {w} not on its assembly");
                let inst = SpringInst {
                    asm: a,
                    body: m.body - asm[a].cg0,
                    pickup,
                    second,
                    offset: m.offset,
                    free_length: design_length,
                    design_length,
                    axle,
                    law: m.law,
                    r0,
                };
                if matches!(m.law, UnitLaw::Damper | UnitLaw::DamperBare | UnitLaw::Stops) {
                    dampers.push(inst);
                } else {
                    mains.push((w, inst));
                }
            }
        }
        mains.sort_by_key(|m| m.0);
        assert!(mains.iter().map(|m| m.0).eq(0..4), "every wheel needs one load-carrying spring unit");
        let spring_list: Vec<SpringInst> = mains.into_iter().map(|m| m.1).chain(dampers).collect();
        let n_springs = spring_list.len();
        assert!(n_springs <= MAX_SPRINGS, "at most {MAX_SPRINGS} spring/damper units");
        let mut springs: [SpringInst; MAX_SPRINGS] = std::array::from_fn(|i| spring_list[i.min(n_springs - 1)]);

        // Reaction node sets: engine unit, final drives, anti-roll bars.
        let set = |names: &[String], flex: &mut FlexTable| {
            let ids: Vec<usize> = names.iter().map(|n| flex.add(&frame, node(n))).collect();
            NodeSet::new(flex, &ids)
        };
        let engine_set = set(&params.drive.engine_mounts, &mut flex);
        let driven_axle = params.drive.driven_axle;
        let final_inst = |axle: usize, fd: &FinalDrive, axis: Vector3<f64>, flex: &mut FlexTable| {
            let reaction = match &fd.mount {
                DiffMount::Body(names) => Reaction::Body(set(names, flex)),
                DiffMount::Axle => {
                    let a = wheel_at[2 * axle].0;
                    assert_eq!(a, wheel_at[2 * axle + 1].0, "a final drive in the axle needs a beam axle");
                    Reaction::Axle(a)
                }
            };
            FinalInst { axle, axis, reaction, hub: params.axle(axle).hub_reduction() }
        };
        let finals = [
            Some(final_inst(driven_axle, &params.drive.drive, params.drive.crank_axis, &mut flex)),
            match (&params.drive.transfer, &params.drive.centre) {
                (Some(t), _) => Some(final_inst(1 - driven_axle, &t.drive, t.input_axis, &mut flex)),
                (None, Some(c)) => Some(final_inst(1 - driven_axle, &c.drive, c.input_axis, &mut flex)),
                (None, None) => None,
            },
        ];
        let arbs: [Option<ArbInst>; 2] = [0, 1].map(|axle| {
            params.axle(axle).suspension.anti_roll_nodes().map(|names| {
                let own = params.axle(axle).own_anti_roll().map(|(pts, k)| {
                    let a = [wheel_at[2 * axle].0, wheel_at[2 * axle + 1].0];
                    ([pts[0] - asm[a[0]].cg0, pts[1] - asm[a[1]].cg0], [pts[0].y, pts[1].y], k)
                });
                ArbInst { axle, set: set(&names, &mut flex), own }
            })
        });

        // Frame twist per unit modal coordinate (deg), from the twist reference nodes.
        let mut twist_coef = [0.0; MAX_FLEX];
        {
            let [tf, tr] = &params.body.twist_nodes;
            let (fr, fl) = (node(&side_name(tf, true)), node(&side_name(tf, false)));
            let (qr, ql) = (node(&side_name(tr, true)), node(&side_name(tr, false)));
            let wf = frame.nodes[fr].z - frame.nodes[fl].z;
            let wr = frame.nodes[qr].z - frame.nodes[ql].z;
            for m in 0..flex.n_modes {
                let t = &frame.phi_t[m];
                let tw = (t[fr].y - t[fl].y) / wf - (t[qr].y - t[ql].y) / wr;
                twist_coef[m] = -tw.to_degrees();
            }
        }

        let m_s = frame.mass;
        let r_cg = frame.cg;
        let i_s = frame.inertia;

        // ---- Static corner loads (rigid statics, cross weight set by the perches) -------
        let g = params.gravity;
        let m_u: f64 = asm[..n_asm].iter().map(|a| a.mass).sum();
        let total = m_s + m_u;
        let cg = (r_cg * m_s + asm[..n_asm].iter().map(|a| a.cg0 * a.mass).sum::<Vector3<f64>>()) / total;
        let wcs: [Vector3<f64>; 4] = std::array::from_fn(|w| {
            let (a, c) = wheel_at[w];
            asm[a].cg0 + asm[a].wheel[c]
        });
        // The load the springs are set for: the car without what is put aboard afterwards (a
        // passenger). With nobody aboard it is the car's own mass and centre, untouched.
        let (set_mass, set_cg) = if frame.def.aboard.is_empty() {
            (total, cg)
        } else {
            let kg: f64 = frame.def.aboard.iter().map(|a| a.1).sum();
            let moment = frame.def.aboard.iter().map(|a| frame.def.nodes[a.0] * a.1).sum::<Vector3<f64>>();
            (total - kg, (cg * total - moment) / (total - kg))
        };
        let wt = set_mass * g;
        let mm = Matrix4::new(
            1.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 1.0, //
            wcs[0].z, wcs[1].z, wcs[2].z, wcs[3].z, //
            1.0, 0.0, 0.0, 1.0,
        );
        let xf = 0.5 * (wcs[0].x + wcs[1].x);
        let xr = 0.5 * (wcs[2].x + wcs[3].x);
        let front_load = wt * (set_cg.x - xr) / (xf - xr);
        let rhs = Vector4::new(front_load, wt - front_load, wt * set_cg.z, params.cross_weight * wt);
        let loads = mm.lu().solve(&rhs).expect("corner loads");
        let design_loads = [loads[0], loads[1], loads[2], loads[3]];

        // ---- Spring perches: static solve per assembly at design pose -------------------
        let mut cache = Cache { poses: std::array::from_fn(|a| asm[a].design_pose()), phi: [0.0; 2], pair: None, steer: 0.0, soil_d: [f64::NAN; 4] };
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        flex.deform(&[0.0; MAX_FLEX], &[0.0; MAX_FLEX], &mut ppos, &mut pvel);
        let mut spring_preload = [0.0; 4];
        let mut motion_ratio = [0.0; 4];
        let ends_at_rest = |a: usize| {
            let mut e = ChassisEnds::default();
            for k in 0..asm[a].n_links {
                e.pos[k] = ppos[asm[a].links[k].pickup] + asm[a].links[k].offset;
            }
            e
        };
        // Wrench on an assembly at rest from gravity and its wheels' design loads.
        let rest_wrench = |a: usize, k: &Kinematics| {
            let mut wrench = Vector6::zeros();
            wrench[1] = -g * asm[a].mass;
            for w in (0..4).filter(|&w| wheels[w].asm == a) {
                let rw = k.rw[wheels[w].coord];
                let contact = rw - Vector3::new(0.0, wcs[w].y, 0.0);
                let f = Vector3::new(0.0, design_loads[w], 0.0);
                let m = contact.cross(&f);
                wrench += Vector6::new(f.x, f.y, f.z, m.x, m.y, m.z);
            }
            wrench
        };
        if let Some(tp) = &twist {
            // The pair's statics: the two wheels' generalised equations with the two
            // springs' forces as unknowns.
            let [l, r] = tp.asm;
            let (el, er) = (ends_at_rest(l), ends_at_rest(r));
            let mut phi = [0.0; 2];
            let (k, m) = tp.kinematics([&asm[l], &asm[r]], [&el, &er], [0.0; 2], [0.0; 2], &mut phi);
            let m = m.expect("twist-beam design pose");
            let mut sid = [0usize; 2];
            let mut cols = [Vector6::zeros(); 2];
            let mut dirs = [Vector3::zeros(); 2];
            let mut mat = nalgebra::Matrix2::zeros();
            let mut rhs = nalgebra::Vector2::zeros();
            for (b, a) in [l, r].into_iter().enumerate() {
                sid[b] = (0..4).find(|&i| springs[i].asm == a).expect("twist-beam spring");
                let sp = &springs[sid[b]];
                dirs[b] = (asm[a].cg0 + sp.body - sp.top(&ppos, &pvel).0).normalize();
                let mo = sp.body.cross(&dirs[b]);
                cols[b] = Vector6::new(dirs[b].x, dirs[b].y, dirs[b].z, mo.x, mo.y, mo.z);
                let wr = rest_wrench(a, &k[b]);
                for j in 0..2 {
                    rhs[j] -= m.tw[b][j].dot(&wr);
                }
            }
            for j in 0..2 {
                for b in 0..2 {
                    mat[(j, b)] = m.tw[b][j].dot(&cols[b]);
                }
            }
            let fs = mat.lu().solve(&rhs).expect("twist-beam static solve");
            for b in 0..2 {
                let i = sid[b];
                springs[i].free_length = springs[i].trimmed(&params, fs[b]);
                spring_preload[i] = fs[b];
                // Motion ratio in heave: both wheels together.
                let tw = m.tw[b][0] + m.tw[b][1];
                let pt = springs[i].body;
                let v = Vector3::new(tw[0], tw[1], tw[2]) + Vector3::new(tw[3], tw[4], tw[5]).cross(&pt);
                motion_ratio[i] = -dirs[b].dot(&v);
            }
        }
        for a in 0..n_asm {
            if twist.as_ref().is_some_and(|t| t.asm.contains(&a)) {
                continue;
            }
            let e = ends_at_rest(a);
            let k = asm[a].kinematics(&e, &[0.0; 2], &[0.0; 2], &mut cache.poses[a]);
            let mut wrench = Vector6::zeros();
            wrench[1] = -g * asm[a].mass;
            let wheel_ids: Vec<usize> = (0..4).filter(|&w| wheels[w].asm == a).collect();
            for &w in &wheel_ids {
                let rw = k.rw[wheels[w].coord];
                let contact = rw - Vector3::new(0.0, wcs[w].y, 0.0);
                let f = Vector3::new(0.0, design_loads[w], 0.0);
                let m = contact.cross(&f);
                wrench += Vector6::new(f.x, f.y, f.z, m.x, m.y, m.z);
            }
            let sids: Vec<usize> = (0..4).filter(|&i| springs[i].asm == a).collect();
            let pts: Vec<Vector3<f64>> = sids.iter().map(|&i| springs[i].body).collect();
            let dirs: Vec<Vector3<f64>> = sids
                .iter()
                .map(|&i| springs[i].design_dir(asm[a].cg0 + springs[i].body, &ppos, &pvel))
                .collect();
            let (_, fs) = static_spring_forces(&asm[a], &k, &pts, &dirs, &wrench);
            let tw = asm[a].coordinate_twists(&k);
            for (j, &i) in sids.iter().enumerate() {
                springs[i].free_length = springs[i].trimmed(&params, fs[j]);
                spring_preload[i] = fs[j];
                // Motion ratio dL/ds for that wheel's heave (beam axle: both coordinates).
                let mut twist = Vector6::zeros();
                for c in 0..asm[a].n_coords {
                    twist += tw[c];
                }
                let v = Vector3::new(twist[0], twist[1], twist[2]) + Vector3::new(twist[3], twist[4], twist[5]).cross(&pts[j]);
                motion_ratio[i] = -dirs[j].dot(&v);
            }
        }
        // Front geometry characteristics (rigid frame, right wheel).
        let mut front_toe_deg = [0.0; 3];
        let mut front_camber_deg = [0.0; 3];
        let angles = |rack: f64, s: f64| {
            let mut e = ChassisEnds::default();
            let (a1, c1) = wheel_at[1];
            let a = &asm[a1];
            for k in 0..a.n_links {
                e.pos[k] = ppos[a.links[k].pickup] + a.links[k].offset;
                if a.links[k].rack {
                    e.pos[k].z += rack;
                }
            }
            let mut pose = a.design_pose();
            let mut sv = [0.0; 2];
            sv[c1] = s;
            let k = a.kinematics(&e, &sv, &[0.0; 2], &mut pose);
            let axis = match &knuckles[0] {
                None => k.rot * wheels[1].axis,
                Some(n) => {
                    let m = n.motion(&k, ppos[n.pickup], Vector3::zeros(), (rack, 0.0)).unwrap_or_else(|| panic!("the steering's rods do not reach at full lock"));
                    m.rot[1] * wheels[1].axis
                }
            };
            let f = axis.cross(&Vector3::y());
            let toe_in = -(f.z.atan2(f.x)).to_degrees();
            let camber = axis.y.clamp(-1.0, 1.0).asin().to_degrees();
            (toe_in, camber)
        };
        for (i, s) in [-0.03, 0.0, 0.03].iter().enumerate() {
            let (t, c) = angles(0.0, *s);
            front_toe_deg[i] = t;
            front_camber_deg[i] = c;
        }
        let full_lock_deg = -angles(params.steering.rack_travel * params.steering.rack_per_rad.signum(), 0.0).0;
        let corner_mass = |i: usize, unsprung: f64| design_loads[i] / g - unsprung;
        // The axle's: on rubber each side has the rate of its own load, and the mean counts.
        let wheel_rate = |w: usize| {
            let at = |w: usize| springs[w].rate(&params, spring_preload[w]) * motion_ratio[w].powi(2);
            let coil = if w == 0 { &params.front_coilover } else { &params.rear_coilover };
            if coil.rubber.is_some() { 0.5 * (at(w) + at(w + 1)) } else { at(w) }
        };
        let (k_wf, k_wr) = (wheel_rate(0), wheel_rate(2));
        // Unsprung mass per wheel: its assembly's share.
        let unsprung = |w: usize| {
            let a = &asm[wheel_at[w].0];
            a.mass / a.n_coords as f64
        };
        let mf = 0.5 * (corner_mass(0, unsprung(0)) + corner_mass(1, unsprung(1)));
        let mr = 0.5 * (corner_mass(2, unsprung(2)) + corner_mass(3, unsprung(3)));
        let tau = std::f64::consts::TAU;
        let info = CarInfo {
            total_mass: total,
            sprung_mass: m_s,
            unsprung_mass: m_u,
            sprung_cg: r_cg,
            sprung_inertia: i_s,
            cg,
            design_loads,
            stood_after: 0.0,
            frame_tube_mass: frame.tube_mass,
            frame_panel_mass: frame.panel_mass,
            frame_nodes: frame.nodes.len(),
            frame_tubes: frame.tubes.iter().filter(|t| t.kind != crate::frame::TubeKind::Panel).count(),
            frame_elements: frame.tubes.len(),
            rigid_modes: frame.rigid_modes,
            torsional_stiffness: frame.torsional_stiffness,
            elastic_freqs_hz: frame.elastic_freqs_hz.clone(),
            retained_freqs_hz: frame.omega.iter().map(|w| w / tau).collect(),
            motion_ratio,
            wheel_rate: [k_wf, k_wr],
            ride_freq_hz: [(k_wf / mf).sqrt() / tau, (k_wr / mr).sqrt() / tau],
            spring_preload,
            front_toe_deg,
            front_camber_deg,
            full_lock_deg,
        };

        // Body contact points against the ground (see `BodyContact`).
        let mut under = [(0usize, Vector3::zeros()); MAX_UNDER];
        let mut n_under = 0;
        let bc = &params.body.contact;
        assert!(
            2 * (bc.points.len() + bc.skin.len()) <= MAX_UNDER,
            "at most {} body contact pairs",
            MAX_UNDER / 2
        );
        for (name, dy) in &bc.points {
            for right in [false, true] {
                under[n_under] = (flex.add(&frame, node(&side_name(name, right))), Vector3::new(0.0, *dy, 0.0));
                n_under += 1;
            }
        }
        // (skin points after the frame's, so those keep their places)
        for (name, o) in &bc.skin {
            for right in [false, true] {
                let off = crate::axle::mirror(Vector3::new(o[0], o[1], o[2]), right);
                under[n_under] = (flex.add(&frame, node(&side_name(name, right))), off);
                n_under += 1;
            }
        }
        let env = [EnvTable::new(params.tyre_front.radius), EnvTable::new(params.tyre_rear.radius)];

        let transfer = if params.drive.transfer.as_ref().is_some_and(|t| t.engaged) { TransferPlace::High4 } else { TransferPlace::High2 };
        let driven_wheels = [2 * driven_axle, 2 * driven_axle + 1];
        let model = Box::new(Model {
            terrain: Arc::new(Flat::default()),
            env,
            under,
            n_under,
            p: params,
            frame,
            flex,
            asm,
            n_asm,
            asm_names,
            asm_wheels,
            springs,
            n_springs,
            struts,
            wheels,
            arbs,
            engine_set,
            finals,
            driven_axle,
            driven_wheels,
            m_s,
            i_s,
            r_cg,
            twist_coef,
            twist,
            knuckles,
        });

        // ---- Initial state at design ride height, then settle -------------------------
        let mut x = [0.0; N_X];
        x[P] = r_cg.x;
        x[P + 1] = r_cg.y;
        x[P + 2] = r_cg.z;
        x[Q] = 1.0;
        x[ENG] = model.p.engine.idle_rpm * RPM_TO_RADS;
        x[MAN] = model.p.engine.idle_base;
        let gearbox = Gearbox::new(model.p.start_gear);
        let mut car = Car {
            model,
            x,
            cache,
            gearbox,
            ext_force: Vector3::zeros(),
            ext_moment: Vector3::zeros(),
            telemetry: Telemetry::default(),
            time: 0.0,
            rest: [0.0; N_X],
            rest_cache: cache,
            info,
            fault: None,
            collapse: [0.0; 4],
            under_set: [0.0; MAX_UNDER],
            soil_rut: [0.0; 4],
            transfer,
        };
        assert!(car.steering_reaches(), "the steering's rods do not reach at full lock, both ways, over the axle's travel");
        let hold = Controls { brake: 1.0, handbrake: 1.0, ..Default::default() };
        let dt = car.model.p.max_step;
        let n = (car.model.p.settle_time / dt).round() as usize;
        for i in 0..n {
            car.step(dt, &hold);
            if i == n / 2 {
                // Remove residual rigid-body velocity once mostly settled.
                for k in [V, V + 1, V + 2, W, W + 1, W + 2] {
                    car.x[k] = 0.0;
                }
            }
        }
        let free = Controls::default();
        for _ in 0..200 {
            car.step(dt, &free);
        }
        // Only with someone put aboard: the springs move under them (see
        // `ABOARD_SETTLE_PERIODS`).
        if !car.model.frame.def.aboard.is_empty() {
            let ride = car.info.ride_freq_hz[0].min(car.info.ride_freq_hz[1]);
            let time = (ABOARD_SETTLE_PERIODS / ride).min(ABOARD_SETTLE_MAX);
            for _ in 0..(time / dt).round() as usize {
                car.step(dt, &free);
            }
        }
        // A wheel on a trailing arm moves fore and aft with its travel: where the springs were set to another height, its
        // tyre is wound up by the brakes above and the car springs back as they let go. It is given the time to
        // come to a stand; one that stands already is not touched.
        if !car.stands_still() {
            let steps = |t: f64| (t / dt).round() as usize;
            let mut still = 0;
            for _ in 0..steps(STILL_WITHIN) {
                car.step(dt, &free);
                car.info.stood_after += dt;
                still = if car.stands_still() { still + 1 } else { 0 };
                if still >= steps(STILL_FOR) || car.fault.is_some() {
                    break;
                }
            }
        }
        car.time = 0.0;
        car.rest = car.x;
        car.rest_cache = car.cache;
        car.step_inputs_telemetry();
        car
    }

    fn inputs(&self, c: &Controls) -> Inputs {
        let p = &self.model.p;
        let gb = &self.gearbox;
        let gear = gb.gear;
        let blip_ratio = if p.driveline.auto_blip { gb.blip_gear().and_then(|g| self.engine_ratio(g)) } else { None };
        let low = self.low_range();
        let gbox_ratio = p.driveline.gearbox_ratio(gear);
        let efficiency = p.driveline.efficiency(gear);
        Inputs {
            rack_cmd: c.steer.clamp(-1.0, 1.0) * p.steering.rack_travel * p.steering.rack_per_rad.signum(),
            throttle: c.throttle.clamp(0.0, 1.0),
            brake: c.brake.clamp(0.0, 1.0),
            handbrake: c.handbrake.clamp(0.0, 1.0),
            clutch_pedal: c.clutch.clamp(0.0, 1.0),
            ratio: self.engine_ratio(gear),
            gbox_ratio: low.map_or(gbox_ratio, |l| gbox_ratio * l.ratio),
            efficiency: low.map_or(efficiency, |l| efficiency * l.efficiency),
            shift_factor: gb.clutch_factor(),
            clutch_locked: gb.clutch_locked,
            fuel: gb.fuel(),
            blip_ratio,
            transfer: self.transfer_engaged(),
            ext_force: self.ext_force,
            ext_moment: self.ext_moment,
            collapse: self.collapse,
            under_set: self.under_set,
            soil_rut: self.soil_rut,
        }
    }

    /// The low range's gears, while they are in.
    fn low_range(&self) -> Option<LowRange> {
        if self.transfer != TransferPlace::Low4 {
            return None;
        }
        self.model.p.drive.transfer.as_ref()?.low_range
    }

    /// Engine speed over the driven carrier's in a gear, the low range included if it is in.
    fn engine_ratio(&self, gear: i32) -> Option<f64> {
        let high = self.model.p.driveline.overall_ratio(gear)?;
        Some(self.low_range().map_or(high, |l| high * l.ratio))
    }

    fn step_inputs_telemetry(&mut self) {
        let inp = self.inputs(&Controls::default());
        let mut dx = [0.0; N_X];
        let mut out = EvalOut::default();
        let mut cache = self.cache;
        let _ = self.model.eval(&self.x, &inp, &mut cache, &mut dx, Some(&mut out));
        self.telemetry = out.tele;
        self.telemetry.time = self.time;
        self.telemetry.gear = self.gearbox.gear;
        self.telemetry.shift_refusal = self.gearbox.refusal.code();
    }

    /// Advance by `dt` seconds (subdivided into steps no longer than `max_step`). A step
    /// the model cannot take (see `Fault`) is refused: the state stays as it was before it,
    /// `fault()` says why, and the car stays frozen until it is reset. Never panics.
    pub fn step(&mut self, dt: f64, c: &Controls) {
        if self.fault.is_some() {
            self.ext_force = Vector3::zeros();
            self.ext_moment = Vector3::zeros();
            return;
        }
        if c.shift_up {
            self.gearbox.shift(&self.model.p.driveline, true);
        }
        if c.shift_down {
            self.gearbox.shift(&self.model.p.driveline, false);
        }
        let n = ((dt / self.model.p.max_step) - 1e-9).ceil().max(1.0) as usize;
        let h = dt / n as f64;
        for _ in 0..n {
            let inp = self.inputs(c);
            let (x0, cache0) = (self.x, self.cache);
            let Car { model, x, cache, telemetry, .. } = self;
            let mut first = true;
            let mut out = EvalOut::default();
            let mut fault = None;
            rk4_step(x, h, |s, d| {
                let r = if first {
                    first = false;
                    model.eval(s, &inp, cache, d, Some(&mut out))
                } else {
                    model.eval(s, &inp, cache, d, None)
                };
                if let Err(f) = r {
                    fault = fault.or(Some(f));
                }
            });
            if fault.is_none() && !self.x.iter().all(|v| v.is_finite()) {
                fault = Some(Fault::NonFinite);
            }
            if let Some(f) = fault {
                self.x = x0;
                self.cache = cache0;
                self.fault = Some(f);
                break;
            }
            *telemetry = out.tele;
            telemetry.time = self.time;
            telemetry.gear = self.gearbox.gear;
            // A wheel loaded through its rim beyond `rim.max` has bent its suspension: the
            // excess deflection is permanent (dissipated, not given back).
            let (rim, bc) = (&self.model.p.rim, &self.model.p.body.contact);
            for w in 0..4 {
                self.collapse[w] = self.collapse[w].max(out.rim_pen[w] - rim.max / rim.k);
            }
            // A body point pressed in beyond its crush load keeps the excess as a dent: only
            // while it goes into the ground (`under_pen` is left at 0 for a point sliding
            // along or coming out), measured across the surface. All of it: the depth past
            // the crush load is plastic however deep (capped at 127 mm, the depth beyond was
            // a constant 20 kN spring that gave its energy back, and cars dropped on their
            // roofs bounced metres high).
            for (set, pen) in self.under_set.iter_mut().zip(out.under_pen) {
                *set = set.max(pen - bc.max / bc.k);
            }
            // Soil: the rut follows a deeper compression at once (plastic) and a shallower
            // one over a contact length of travel (fresh soil arrives under the flat).
            // Off soil the rut and the dug-out ground are gone.
            for w in 0..4 {
                let so = &out.soil[w];
                if !so.on {
                    self.soil_rut[w] = 0.0;
                    self.x[DUG + w] = 0.0;
                    continue;
                }
                let radius = self.model.tyre(self.model.wheels[w].front).radius;
                let l = if so.length > 1e-3 { so.length } else { radius };
                let roll = (so.v_travel * h / l).min(1.0);
                let rut = &mut self.soil_rut[w];
                if so.compression >= *rut {
                    *rut = so.compression;
                } else {
                    *rut -= (*rut - so.compression) * roll;
                }
            }
            // Renormalise the quaternion; wrap spin angles.
            let qn = (self.x[Q..Q + 4].iter().map(|v| v * v).sum::<f64>()).sqrt();
            for i in 0..4 {
                self.x[Q + i] /= qn;
                self.x[ANG + i] = angle_wrap(self.x[ANG + i]);
            }
            let forward = self.output_forward();
            if self.model.p.driveline.crash_box.is_some() {
                self.step_crash_box(h, c.clutch, forward);
            } else {
                self.gearbox.update(&self.model.p.driveline, h, forward);
            }
            self.telemetry.shift_refusal = self.gearbox.refusal.code();
            let carrier = self.model.carrier(&self.x);
            let w_in = self.engine_ratio(self.gearbox.gear).map(|r| r * carrier).unwrap_or(0.0);
            self.gearbox.update_clutch(&self.model.p.driveline, self.x[ENG], w_in, c.clutch);
            self.time += h;
        }
        self.ext_force = Vector3::zeros();
        self.ext_moment = Vector3::zeros();
    }

    fn output_forward(&self) -> Forward {
        let dw = self.model.driven_wheels;
        let carrier = self.model.carrier(&self.x);
        let ahead = self.chassis_pose().rotation * Vector3::x();
        let rolling = self.velocity().dot(&ahead) / self.model.tyre(self.model.wheels[dw[0]].front).radius;
        let ratio = self.model.p.driveline.final_drive * self.low_range().map_or(1.0, |l| l.ratio);
        Forward { shaft: carrier * ratio, rolling: rolling * ratio }
    }

    /// A gearbox without synchromesh: its own step (input shaft, dogs, assisted change)
    /// and the angular momentum it exchanges with the engine and the driven wheels.
    fn step_crash_box(&mut self, h: f64, pedal: f64, forward: Forward) {
        let low = self.low_range().map(|l| l.ratio);
        let p = &self.model.p;
        let dw = self.model.driven_wheels;
        let mut carrier = 0.5 * (self.x[SPIN + dw[0]] + self.x[SPIN + dw[1]]);
        let mut i_c = self.model.wheels[dw[0]].inertia + self.model.wheels[dw[1]].inertia;
        if let Some(l) = low {
            // The box sees the wheels through the low range.
            carrier *= l;
            i_c /= l * l;
        }
        let e = &p.engine;
        let out = self.gearbox.update_crash(
            &p.driveline,
            h,
            self.x[ENG],
            e.inertia,
            carrier,
            i_c,
            pedal.clamp(0.0, 1.0),
            e.idle_rpm * RPM_TO_RADS,
            e.limiter_rpm * RPM_TO_RADS,
            forward,
        );
        self.x[ENG] = out.engine_omega;
        for w in dw {
            self.x[SPIN + w] += low.map_or(out.carrier_delta, |l| out.carrier_delta / l);
        }
        self.telemetry.gearbox_input_rpm = self.gearbox.input_omega / RPM_TO_RADS;
        self.telemetry.grind_rpm = self.gearbox.grind_speed / RPM_TO_RADS;
        self.telemetry.grind_torque = self.gearbox.grind_torque;
        self.telemetry.grind_rate = self.gearbox.grind_rate;
    }

    /// The gearbox state (gear, change in progress, input shaft of a box without
    /// synchromesh).
    pub fn gearbox(&self) -> &Gearbox {
        &self.gearbox
    }

    /// Place the settled car with its chassis origin at `pos` (x, z on the ground; y is an
    /// offset above the settled height) and heading `yaw` [rad] about world Y.
    pub fn reset(&mut self, pos: Vector3<f64>, yaw: f64) {
        self.reset_near(pos, yaw, f64::INFINITY);
    }

    /// `reset` onto the terrain level nearest `level` (world Y; see `Terrain::height_near`),
    /// e.g. the road in a tunnel rather than the hill above it.
    pub fn reset_near(&mut self, pos: Vector3<f64>, yaw: f64, level: f64) {
        let rest = self.rest;
        let q0 = UnitQuaternion::from_quaternion(Quaternion::new(rest[Q], rest[Q + 1], rest[Q + 2], rest[Q + 3]));
        let cg0 = Vector3::new(rest[P], rest[P + 1], rest[P + 2]);
        let origin0 = cg0 - q0 * self.model.r_cg;
        let qy = UnitQuaternion::from_axis_angle(&Vector3::y_axis(), yaw);
        let q = qy * q0;
        let ground = self.model.terrain.height_near(pos.x, pos.z, level);
        let origin = Vector3::new(pos.x, origin0.y + pos.y + ground, pos.z);
        let cg = origin + q * self.model.r_cg;
        self.x = rest;
        self.no_boost_without_turbo();
        self.x[P..P + 3].copy_from_slice(cg.as_slice());
        let qc = q.quaternion();
        self.x[Q] = qc.w;
        self.x[Q + 1] = qc.i;
        self.x[Q + 2] = qc.j;
        self.x[Q + 3] = qc.k;
        for k in V..V + 6 {
            self.x[k] = 0.0;
        }
        self.cache = self.rest_cache;
        let lift = self.reset_lift(ground, pos.y);
        if lift > 0.0 {
            self.x[P + 1] += lift;
        }
        self.fault = None;
        self.collapse = [0.0; 4];
        self.under_set = [0.0; MAX_UNDER];
        self.soil_rut = [0.0; 4];
        self.x[DUG..DUG + 4].fill(0.0);
        self.gearbox = Gearbox::new(self.model.p.start_gear);
        self.ext_force = Vector3::zeros();
        self.ext_moment = Vector3::zeros();
        self.time = 0.0;
        self.step_inputs_telemetry();
    }

    /// How far to raise a car just reset to its rest pose `above` over `ground` (the
    /// ground under its centre) so it starts clear of the ground under the rest of it: by as
    /// much as the ground under any wheel stands over the ground under the centre less what
    /// the caller already added (`above`, e.g. the road scenes' 0.12 m), or any body contact
    /// point (frame and skin, at the frame's rest shape and that height) starts under the
    /// ground, whichever is more; 0 on level ground. Each point asks for the ground at its
    /// own height, as its contact does (`Terrain::height_near`): beside a bridge deck the
    /// ground it stands on, not the deck over it. Before, only the ground under the centre
    /// counted, and a car reset beside a kerb or a wall's felt top could start with a wheel
    /// or its nose in it. The car is not tilted to the ground: on a street steeper than
    /// about 10 % the uphill wheels still need lifting past the road scenes' 0.12 m (at
    /// every lane reset point of the route, 2-5 % of them by 2 cm or more, the most
    /// 0.45 m on a 17 % village street), and it drops that far onto its wheels.
    fn reset_lift(&self, ground: f64, above: f64) -> f64 {
        let p = &self.model.p;
        let t = &self.model.terrain;
        let pose = self.chassis_pose();
        let mut lift: f64 = 0.0;
        for i in 0..4 {
            let w = self.wheel_pose(i).translation.vector;
            lift = lift.max(t.height_near(w.x, w.z, w.y) - ground - above);
        }
        let f = &p.body.frame;
        let bc = &p.body.contact;
        let pts = bc
            .points
            .iter()
            .map(|(n, dy)| (n, [0.0, *dy, 0.0]))
            .chain(bc.skin.iter().map(|(n, o)| (n, *o)));
        for (name, o) in pts {
            for right in [false, true] {
                let Some(i) = f.try_index(&side_name(name, right)) else {
                    continue;
                };
                let off = crate::axle::mirror(Vector3::new(o[0], o[1], o[2]), right);
                let pw = pose * Point3::from(f.nodes[i] + off);
                lift = lift.max(t.height_near(pw.x, pw.z, pw.y) - pw.y);
            }
        }
        lift
    }

    /// Apply a world-space force at a world point during the next `step` only.
    pub fn add_external_force(&mut self, world_force: Vector3<f64>, world_point: Point3<f64>) {
        self.ext_force += world_force;
        self.ext_moment += world_point.coords.cross(&world_force);
    }

    fn quat(&self) -> UnitQuaternion<f64> {
        UnitQuaternion::from_quaternion(Quaternion::new(self.x[Q], self.x[Q + 1], self.x[Q + 2], self.x[Q + 3]))
    }

    /// Chassis frame → world.
    pub fn chassis_pose(&self) -> Isometry3<f64> {
        let q = self.quat();
        let cg = Vector3::new(self.x[P], self.x[P + 1], self.x[P + 2]);
        let origin = cg - q * self.model.r_cg;
        Isometry3::from_parts(Translation3::from(origin), q)
    }

    /// Undeformed frame nodes, chassis frame.
    pub fn frame_nodes(&self) -> &[Point3<f64>] {
        &self.model.frame.nodes
    }

    /// Frame members (steel tubes and equivalent panel braces).
    pub fn frame_tubes(&self) -> &[Tube] {
        &self.model.frame.tubes
    }

    /// Frame nodes with modal deflection scaled by `exaggeration`, chassis frame.
    pub fn deformed_nodes(&self, exaggeration: f64, out: &mut Vec<Point3<f64>>) {
        let f = &self.model.frame;
        out.clear();
        for (i, n) in f.nodes.iter().enumerate() {
            let mut d = Vector3::zeros();
            for m in 0..f.n_flex() {
                d += f.phi_t[m][i] * self.x[MQ + m];
            }
            out.push(n + d * exaggeration);
        }
    }

    /// Axial strain per member (same order as `frame_tubes`).
    pub fn tube_strain(&self, out: &mut Vec<f64>) {
        let f = &self.model.frame;
        out.clear();
        for t in 0..f.tubes.len() {
            let mut s = 0.0;
            for m in 0..f.n_flex() {
                s += f.strain[m][t] * self.x[MQ + m];
            }
            out.push(s);
        }
    }

    #[allow(clippy::type_complexity)]
    fn current_kinematics(&self) -> ([Kinematics; MAX_ASM], [ChassisEnds; MAX_ASM], [Vector3<f64>; MAX_PICKUPS], [Option<KnuckleMotion>; 2]) {
        let mut cache = self.cache;
        let rack = (self.x[RACK], 0.0, 0.0);
        let (k, e, ppos, pvel) = self.model.kinematics(&self.x, rack, &mut cache);
        // (a state whose rods do not reach is one `step` refused: drawn as if unsteered)
        let n = self.model.knuckles(&k, &ppos, &pvel, (self.x[RACK], 0.0)).unwrap_or([None; 2]);
        (k, e, ppos, n)
    }

    /// World pose of wheel `i` (0 FL, 1 FR, 2 RL, 3 RR): origin at the wheel centre, axes
    /// X forward, Y up, Z right in the wheel's own frame (spin is about −Z, positive
    /// rolling forward), including steer, camber and spin angle.
    pub fn wheel_pose(&self, i: usize) -> Isometry3<f64> {
        let (k, _, _, n) = self.current_kinematics();
        let wd = &self.model.wheels[i];
        let kin = &k[wd.asm];
        let chassis = self.chassis_pose();
        let r_static = UnitQuaternion::from_matrix(&wd.rot_static);
        let spin = UnitQuaternion::from_axis_angle(&-Vector3::z_axis(), self.x[ANG + i]);
        let (c, carrier) = carrier_pose(kin, wd, i, &n);
        let rot = chassis.rotation * carrier * r_static * spin;
        Isometry3::from_parts(Translation3::from(chassis * Point3::from(c)).into(), rot)
    }

    /// Suspension members as world segments (chassis end, assembly end): each assembly's
    /// links in assembly order (front axle first, left before right; the roadster: FL
    /// links (lower front, lower rear, upper front, upper rear, tie rod), FR links, de Dion
    /// links (A-frame left, A-frame right, radius arm left, radius arm right)), then the
    /// spring/damper units (each wheel's load-carrying unit FL, FR, RL, RR, then separate
    /// dampers; top first). The stops on a leaf's line are not drawn: they share the
    /// leaf's. Last, for an axle with steering knuckles: the drag link (from the drop arm's
    /// ball) and the track rod (left to right).
    pub fn links(&self, out: &mut Vec<(Point3<f64>, Point3<f64>)>) {
        let (k, e, ppos, n) = self.current_kinematics();
        let pose = self.chassis_pose();
        out.clear();
        for a in 0..self.model.n_asm {
            for l in 0..self.model.asm[a].n_links {
                let ce = Point3::from(e[a].pos[l]);
                let be = match &self.model.asm[a].links[l].line {
                    None => Point3::from(k[a].pose.p + k[a].r[l]),
                    // A plane row: drawn to its assembly point (a strut: along the strut).
                    Some(ln) => Point3::from(k[a].pose.p + k[a].rot * ln.point),
                };
                out.push((pose * ce, pose * be));
            }
        }
        for sp in &self.model.springs[..self.model.n_springs] {
            if sp.law == UnitLaw::Stops {
                continue;
            }
            let kin = &k[sp.asm];
            let top = match sp.second {
                None => Point3::from(ppos[sp.pickup]),
                // A leaf: drawn to the point between its eye and shackle.
                Some((p2, w)) => Point3::from(ppos[sp.pickup] * (1.0 - w) + ppos[p2] * w),
            };
            let bot = Point3::from(kin.pose.p + kin.rot * sp.body);
            out.push((pose * top, pose * bot));
        }
        for (pair, n) in self.model.knuckles.iter().zip(&n) {
            let (Some(pair), Some(n)) = (pair, n) else { continue };
            let at = |r: Vector3<f64>| pose * Point3::from(k[pair.asm].pose.p + r);
            out.push((pose * Point3::from(n.ball), at(n.drag)));
            out.push((at(n.track[0]), at(n.track[1])));
        }
    }

    /// Which of `links` is wheel `i`'s spring (FL, FR, RL, RR): the unit that carries its load.
    pub fn spring_link(&self, i: usize) -> usize {
        let arms: usize = (0..self.model.n_asm)
            .map(|a| self.model.asm[a].n_links)
            .sum();
        // (The wheels' units come first among the springs, and none of them is a stop.)
        arms + i
    }

    pub fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }

    // ---- Extra accessors (beyond the core app API) --------------------------------------

    pub fn info(&self) -> &CarInfo {
        &self.info
    }

    /// Swap the engine while running (torque map, friction, inertia, limiter). The engine
    /// speed state carries over; the installed mass is not changed.
    pub fn set_engine(&mut self, engine: crate::engine::EngineParams) {
        self.model.p.engine = engine;
        self.no_boost_without_turbo();
    }

    fn no_boost_without_turbo(&mut self) {
        if self.model.p.engine.turbo.is_none() {
            self.x[TURBO..TURBO + 2].fill(0.0);
        }
    }

    pub fn params(&self) -> &CarParams {
        &self.model.p
    }

    pub fn frame_model(&self) -> &FrameModel {
        &self.model.frame
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn gear(&self) -> i32 {
        self.gearbox.gear
    }

    /// Select neutral at once, from any gear or mid-change.
    pub fn shift_neutral(&mut self) {
        // With synchromesh plain neutral (as before); without, the lever held in neutral
        // remembering the gear it came from.
        self.gearbox.lever_neutral(&self.model.p.driveline);
    }

    /// Sprung-CG velocity, world [m/s].
    pub fn velocity(&self) -> Vector3<f64> {
        Vector3::new(self.x[V], self.x[V + 1], self.x[V + 2])
    }

    /// Angular velocity, chassis axes [rad/s].
    pub fn angular_velocity(&self) -> Vector3<f64> {
        Vector3::new(self.x[W], self.x[W + 1], self.x[W + 2])
    }

    /// Sprung-CG position, world.
    pub fn cg_position(&self) -> Point3<f64> {
        Point3::new(self.x[P], self.x[P + 1], self.x[P + 2])
    }

    /// Norm of the raw state quaternion (should stay 1).
    pub fn quaternion_norm(&self) -> f64 {
        self.x[Q..Q + 4].iter().map(|v| v * v).sum::<f64>().sqrt()
    }

    /// Engine speed [rad/s].
    pub fn engine_speed(&self) -> f64 {
        self.x[ENG]
    }

    /// Whether applying `p` needs a full rebuild of the model (false: only fields that the
    /// per-step evaluation reads directly differ from the current set-up).
    pub fn needs_rebuild(&self, p: &CarParams) -> bool {
        let mut probe = p.clone();
        let old = &self.model.p;
        probe.tyres = old.tyres.clone();
        probe.tyre_front = old.tyre_front.clone();
        probe.tyre_rear = old.tyre_rear.clone();
        probe.front_arb = old.front_arb;
        probe.rear_arb = old.rear_arb;
        probe.engine = old.engine.clone();
        probe.driveline = old.driveline.clone();
        probe.brakes = old.brakes.clone();
        probe.aero = old.aero.clone();
        probe.steering = old.steering.clone();
        for (n, o) in [(&mut probe.front_coilover, &old.front_coilover), (&mut probe.rear_coilover, &old.rear_coilover)] {
            n.bump_damping = o.bump_damping;
            n.rebound_damping = o.rebound_damping;
            n.bump_gap = o.bump_gap;
            n.bump_rate = o.bump_rate;
            n.droop_gap = o.droop_gap;
            n.droop_rate = o.droop_rate;
        }
        probe.start_gear = old.start_gear;
        probe.settle_time = old.settle_time;
        format!("{probe:?}") != format!("{old:?}")
    }

    /// Whether the rods of the steering knuckles, if the car has any, reach at full lock both
    /// ways, with the axles at design height and with each wheel where it meets its bump stop or
    /// its droop limit.
    fn steering_reaches(&self) -> bool {
        let m = &self.model;
        if m.knuckles.iter().all(|k| k.is_none()) {
            return true;
        }
        let stops = |c: &CoilOver| [c.bump_gap, -c.droop_gap];
        let (f, r) = (stops(&m.p.front_coilover), stops(&m.p.rear_coilover));
        [1.0, -1.0].iter().all(|way| {
            let reaches = |s: [f64; 4]| self.wheel_poses_at(s, way * m.p.steering.rack_travel).is_some();
            reaches([0.0; 4]) && (0..4).all(|k| reaches([f[k % 2], f[k / 2], r[k % 2], r[k / 2]]))
        })
    }

    /// Swap in a new parameter set while driving. Parameters read every step (tyres,
    /// damper and bump-stop rates, ARB, engine, driveline/LSD, brakes, aero, steering) are
    /// swapped in place. Anything else (geometry, masses, springs and perches, cross weight,
    /// frame, alignment) rebuilds the model as `Car::new` does (FEM, modes, linkages,
    /// perches; ~100 ms) and carries the motion over: pose, velocities, wheel and engine
    /// speeds, gear and clutch latch, time; suspension, carcass and modal states are kept as
    /// deviations from the new rest state. On error the car is left unchanged.
    pub fn apply_params(&mut self, p: CarParams) -> Result<(), String> {
        if crate::car_file::has_non_finite(&format!("{p:?}")) {
            return Err("parameters contain a non-finite number".into());
        }
        if p.max_step <= 0.0 || p.gravity <= 0.0 {
            return Err("max_step and gravity must be positive".into());
        }
        if p.steering.assist.is_some_and(|a| !(a.max >= 0.0 && a.full_at > 0.0)) {
            return Err("the steering's assist: full_at is above 0, max is not below".into());
        }
        // Cheap path: only fields that the per-step evaluation reads directly changed.
        if !self.needs_rebuild(&p) {
            let saved = std::mem::replace(&mut self.model.p, p);
            if !self.steering_reaches() {
                self.model.p = saved;
                return Err("the steering's rods do not reach at full lock".into());
            }
            if self.check_finite() {
                self.no_boost_without_turbo();
                self.step_inputs_telemetry();
                return Ok(());
            }
            self.model.p = saved;
            return Err("new parameters give a non-finite state derivative".into());
        }
        // Full rebuild.
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Car::new(p)));
        let mut new = match built {
            Ok(c) => c,
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "unknown error".into());
                return Err(format!("could not build the car: {msg}"));
            }
        };
        if !new.x.iter().all(|v| v.is_finite()) || !new.stands_still() {
            return Err("the new set-up does not settle".into());
        }
        let (o, or) = (&self.x, &self.rest);
        let nr = new.rest;
        let mut x = nr;
        let q = |s: &State| UnitQuaternion::from_quaternion(Quaternion::new(s[Q], s[Q + 1], s[Q + 2], s[Q + 3]));
        // Orientation: current orientation with the change of rest attitude applied.
        let qn = q(o) * q(or).inverse() * q(&nr);
        let qc = qn.quaternion();
        x[Q] = qc.w;
        x[Q + 1] = qc.i;
        x[Q + 2] = qc.j;
        x[Q + 3] = qc.k;
        // Position: keep the CG over the same ground point, heave kept as a deviation.
        x[P] = o[P];
        x[P + 2] = o[P + 2];
        x[P + 1] = nr[P + 1] + (o[P + 1] - or[P + 1]);
        for k in (V..V + 6).chain(RACK..RACK + 1).chain(SPIN..SPIN + 8).chain(EX..EX + 8).chain(ENG..ENG + 2).chain(SD..SD + 4).chain(DUG..DUG + 4).chain(TURBO..TURBO + 2) {
            x[k] = o[k];
        }
        for k in S..S + 4 {
            x[k] = nr[k] + (o[k] - or[k]);
        }
        if new.model.flex.n_modes == self.model.flex.n_modes {
            for k in MQ..MQ + 2 * MAX_FLEX {
                x[k] = nr[k] + (o[k] - or[k]);
            }
        }
        new.x = x;
        new.gearbox = self.gearbox;
        new.set_transfer_place(self.transfer);
        // The wheels stay in their ruts and holes on soil (the dug-out ground is carried
        // over with the state above).
        new.soil_rut = self.soil_rut;
        new.time = self.time;
        new.model.terrain = self.model.terrain.clone();
        new.no_boost_without_turbo();
        if !new.check_finite() {
            return Err("carried-over state is not consistent with the new set-up".into());
        }
        new.step_inputs_telemetry();
        *self = new;
        Ok(())
    }

    /// Slower than 1 cm/s and 0.01 rad/s.
    fn stands_still(&self) -> bool {
        self.velocity().norm() <= 1e-2 && self.angular_velocity().norm() <= 1e-2
    }

    fn check_finite(&self) -> bool {
        let inp = self.inputs(&Controls::default());
        let mut dx = [0.0; N_X];
        let mut cache = self.cache;
        self.model.eval(&self.x, &inp, &mut cache, &mut dx, None).is_ok()
    }

    /// Replace the road surface (default: flat at Y = 0). Takes effect from the next step.
    pub fn set_terrain(&mut self, terrain: Arc<dyn Terrain>) {
        self.model.terrain = terrain;
        self.step_inputs_telemetry();
    }

    /// The current road surface.
    pub fn terrain(&self) -> &Arc<dyn Terrain> {
        &self.model.terrain
    }

    /// Put the car in motion: sprung-CG velocity and angular velocity, both in chassis axes.
    /// Each wheel is spun up to free rolling at its hub's forward speed and, with a gear
    /// engaged, the engine to the matching speed with the clutch closed (test scenarios such
    /// as starting in a slide). Suspension and tyre carcass states are left as they are.
    pub fn set_motion(&mut self, v_chassis: Vector3<f64>, w_chassis: Vector3<f64>) {
        let q = self.chassis_pose().rotation;
        let v = q * v_chassis;
        self.x[V..V + 3].copy_from_slice(v.as_slice());
        self.x[W..W + 3].copy_from_slice(w_chassis.as_slice());
        let cg = self.cg_position();
        for i in 0..4 {
            let pw = self.wheel_pose(i);
            let r = q.inverse() * (pw.translation.vector - cg.coords);
            let vh = v_chassis + w_chassis.cross(&r);
            let fwd = q.inverse() * (pw.rotation * Vector3::x());
            let radius = if i < 2 { self.model.p.tyre_front.radius } else { self.model.p.tyre_rear.radius };
            self.x[SPIN + i] = vh.dot(&fwd) / radius;
        }
        if let Some(ratio) = self.engine_ratio(self.gearbox.gear) {
            let carrier = self.model.carrier(&self.x);
            self.x[ENG] = (ratio * carrier).abs().max(self.model.p.engine.idle_rpm * RPM_TO_RADS);
            self.gearbox.clutch_locked = true;
        }
        self.step_inputs_telemetry();
    }

    /// Raw state vector (for diagnostics).
    pub fn state(&self) -> &[f64; STATE_LEN] {
        self.x[..STATE_LEN].try_into().expect("state length")
    }

    /// Put the chassis frame origin at `origin` (world) with attitude `rot`, keeping the
    /// rest of the state (test scenarios: a car on its side or roof, airborne; set the
    /// motion after with `set_motion`; the wheels' ruts and dug-out ground on soil are
    /// kept, as the suspension's permanent set is). Clears a fault.
    pub fn set_pose(&mut self, origin: Vector3<f64>, rot: UnitQuaternion<f64>) {
        let cg = origin + rot * self.model.r_cg;
        self.x[P..P + 3].copy_from_slice(cg.as_slice());
        let q = rot.quaternion();
        (self.x[Q], self.x[Q + 1], self.x[Q + 2], self.x[Q + 3]) = (q.w, q.i, q.j, q.k);
        self.fault = None;
        self.step_inputs_telemetry();
    }

    /// Compliance steer of a twist-beam axle at the last evaluation [rad] (positive: the
    /// axle's wheels turned to the left, about +Y); zero for other cars.
    pub fn rear_compliance_steer(&self) -> f64 {
        self.cache.steer
    }

    /// Mechanical energy of the car [J]: kinetic energy of the sprung mass, of the
    /// unsprung assemblies (at their current pose, with their own motion) and of the
    /// wheel spin, plus potential energy in gravity (world Y). Leaves out the energy
    /// stored in the springs, bump stops, tyre carcasses and frame, and the engine
    /// (energy balance checks).
    pub fn energy(&self) -> f64 {
        let m = &self.model;
        let g = m.p.gravity;
        let q = self.quat();
        let v = Vector3::new(self.x[V], self.x[V + 1], self.x[V + 2]);
        let om = Vector3::new(self.x[W], self.x[W + 1], self.x[W + 2]);
        let cg = Vector3::new(self.x[P], self.x[P + 1], self.x[P + 2]);
        let mut e = 0.5 * m.m_s * v.norm_squared() + 0.5 * om.dot(&(m.i_s * om)) + m.m_s * g * cg.y;
        let (k, _, _, _) = self.current_kinematics();
        for (a, k) in m.asm[..m.n_asm].iter().zip(&k) {
            let r = k.pose.p - m.r_cg;
            let va = v + q * (om.cross(&r) + k.v);
            let wa = om + k.w;
            e += 0.5 * a.mass * va.norm_squared() + 0.5 * wa.dot(&(a.inertia_at(k) * wa)) + a.mass * g * (cg + q * r).y;
        }
        for (w, wd) in m.wheels.iter().enumerate() {
            let shaft_on = self.transfer_engaged() || m.p.drive.centre.is_some() || m.p.drive.transfer.as_ref().is_some_and(|t| !t.freewheel_hubs);
            e += 0.5 * wd.spin_inertia(shaft_on) * self.x[SPIN + w].powi(2);
        }
        e
    }

    /// Why the last step was refused, if it was (the car is frozen until reset).
    pub fn fault(&self) -> Option<Fault> {
        self.fault
    }

    /// Names of the unsprung assemblies, in the order `links` lists them.
    pub fn assembly_names(&self) -> &[&'static str] {
        &self.model.asm_names[..self.model.n_asm]
    }

    /// Lever of the part-time transfer (false if the car has none).
    pub fn transfer_engaged(&self) -> bool {
        self.transfer_place() != TransferPlace::High2
    }

    /// Move the transfer lever: couple the other axle rigidly to the driven one, in the high
    /// range (no effect on a car without a transfer). Takes effect from the next step.
    pub fn set_transfer(&mut self, engaged: bool) {
        self.transfer = if engaged { TransferPlace::High4 } else { TransferPlace::High2 };
    }

    /// Where the transfer lever is (`High2` on a car without one).
    pub fn transfer_place(&self) -> TransferPlace {
        if self.model.p.drive.transfer.is_some() {
            self.transfer
        } else {
            TransferPlace::High2
        }
    }

    /// What part of its torque the clutch can pass now with the pedal at `pedal` (0 up, 1 down):
    /// none in neutral, while a gear changes, and while an automatic clutch is open.
    pub fn clutch_passes(&self, pedal: f64) -> f64 {
        let (dl, gb) = (&self.model.p.driveline, &self.gearbox);
        let Some(ratio) = self.engine_ratio(gb.gear) else { return 0.0 };
        let w_in = ratio * self.model.carrier(&self.x);
        let auto = if dl.auto_clutch { auto_clutch_fraction(dl, self.x[ENG], w_in, gb.clutch_locked) } else { 1.0 };
        auto * (1.0 - pedal).clamp(0.0, 1.0) * gb.clutch_factor()
    }

    /// Whether the transfer has a low range.
    pub fn has_low_range(&self) -> bool {
        self.model.p.drive.transfer.as_ref().is_some_and(|t| t.low_range.is_some())
    }

    /// Move the transfer lever to a place of its own: `Low4` is `High4` on a car without a low
    /// range. Takes effect from the next step, at any speed and with the clutch as it is: the
    /// caller says when a driver may (the clutch takes up the difference in speed).
    pub fn set_transfer_place(&mut self, place: TransferPlace) {
        let low = place == TransferPlace::Low4;
        self.transfer = if low && !self.has_low_range() { TransferPlace::High4 } else { place };
    }

    /// Wheel poses (chassis frame, undeformed frame) at wheel travels `s` (FL, FR, RL, RR;
    /// a beam axle's two wheels together) and rack displacement `rack`, as the kinematics
    /// give them: origin at the wheel centre, axes as in `wheel_pose` without spin. None
    /// where a linkage has no pose (geometry curves, roll centres). A stop on the steering
    /// knuckles holds the rack short of `rack`.
    pub fn wheel_poses_at(&self, s: [f64; 4], rack: f64) -> Option<[Isometry3<f64>; 4]> {
        let m = &self.model;
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        m.flex.deform(&[0.0; MAX_FLEX], &[0.0; MAX_FLEX], &mut ppos, &mut pvel);
        let mut out = [Isometry3::identity(); 4];
        if let Some(tp) = &m.twist {
            let [l, r] = tp.asm;
            let (el, er) = (m.ends(l, &ppos, &pvel, (rack, 0.0, 0.0)), m.ends(r, &ppos, &pvel, (rack, 0.0, 0.0)));
            let (wl, wr) = (m.asm_wheels[l][0], m.asm_wheels[r][0]);
            let mut phi = [0.0; 2];
            let (k, pm) = tp.kinematics([&m.asm[l], &m.asm[r]], [&el, &er], [s[wl], s[wr]], [0.0; 2], &mut phi);
            pm?;
            for (b, w) in [wl, wr].into_iter().enumerate() {
                let rot = k[b].pose.q * UnitQuaternion::from_matrix(&m.wheels[w].rot_static);
                out[w] = Isometry3::from_parts(Translation3::from(k[b].pose.p + k[b].rw[0]), rot);
            }
        }
        for a in 0..m.n_asm {
            if m.twist_half(a) {
                continue;
            }
            let e = m.ends(a, &ppos, &pvel, (rack, 0.0, 0.0));
            let w = m.asm_wheels[a];
            let sv = [s[w[0]], if m.asm[a].n_coords > 1 { s[w[1]] } else { 0.0 }];
            let mut pose = m.asm[a].design_pose();
            let k = m.asm[a].kinematics(&e, &sv, &[0.0; 2], &mut pose);
            if !k.ok {
                return None;
            }
            let mut n = [None; 2];
            for (o, pair) in n.iter_mut().zip(&m.knuckles) {
                if let Some(pair) = pair.as_ref().filter(|p| p.asm == a) {
                    *o = Some(pair.motion(&k, ppos[pair.pickup], Vector3::zeros(), (rack, 0.0))?);
                }
            }
            for c in 0..m.asm[a].n_coords {
                let wd = &m.wheels[w[c]];
                let (centre, carrier) = carrier_pose(&k, wd, w[c], &n);
                let rot = carrier * UnitQuaternion::from_matrix(&wd.rot_static);
                out[w[c]] = Isometry3::from_parts(Translation3::from(centre), rot);
            }
        }
        Some(out)
    }

    /// Energy stored in the suspension and frame [J]: springs (coil, leaf), bump and droop
    /// stops, anti-roll bars and the frame's elastic modes (strain and modal kinetic
    /// energy). With `energy` it makes the car's mechanical energy less the tyres'.
    pub fn stored_energy(&self) -> f64 {
        let m = &self.model;
        let p = &m.p;
        let mut cache = self.cache;
        let (k, _, _, _) = m.kinematics(&self.x, (self.x[RACK], 0.0, 0.0), &mut cache);
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        m.flex.deform(&self.x[MQ..MQ + MAX_FLEX], &self.x[MQD..MQD + MAX_FLEX], &mut ppos, &mut pvel);
        // Integral of the progressive stop law x k (1 + x / 0.010).
        let stop = |rate: f64, x: f64| if x > 0.0 { rate * (0.5 * x * x + x * x * x / 0.030) } else { 0.0 };
        let mut e = 0.0;
        for sp in &m.springs[..m.n_springs] {
            let kin = &k[sp.asm];
            let pt = kin.pose.p + kin.rot * sp.body;
            if let UnitLaw::Torsion { rate, axis } = sp.law {
                let (len, _, _) = sp.torsion(pt, sp.top(&ppos, &pvel).0, axis);
                e += 0.5 * rate / sp.r0.norm_squared() * (sp.free_length - len).powi(2);
                continue;
            }
            let len = (pt - sp.top(&ppos, &pvel).0).norm();
            let co = p.coilover(sp.axle);
            e += match sp.law {
                UnitLaw::CoilOver | UnitLaw::Spring => co.spring_energy(sp.free_length, len),
                UnitLaw::Damper | UnitLaw::DamperBare | UnitLaw::Stops => 0.0,
                UnitLaw::Leaf { rate, .. } => 0.5 * rate * (sp.free_length - len).powi(2),
                UnitLaw::Torsion { .. } => 0.0,
            };
            match sp.law {
                UnitLaw::CoilOver | UnitLaw::Damper | UnitLaw::Stops => {
                    e += stop(co.bump_rate, (sp.design_length - co.bump_gap) - len) + stop(co.droop_rate, len - (sp.design_length + co.droop_gap));
                }
                _ => {}
            }
        }
        for arb in m.arbs.iter().flatten() {
            if let Some((pts, y0, rate)) = arb.own {
                let (l, r) = (&m.wheels[2 * arb.axle], &m.wheels[2 * arb.axle + 1]);
                let yl = k[l.asm].pose.p.y + (k[l.asm].rot * pts[0]).y - y0[0];
                let yr = k[r.asm].pose.p.y + (k[r.asm].rot * pts[1]).y - y0[1];
                e += 0.5 * rate * (yl - yr).powi(2);
                continue;
            }
            let d = self.x[S + 2 * arb.axle] - self.x[S + 2 * arb.axle + 1];
            e += 0.5 * p.arb(arb.axle) * d * d;
        }
        for i in 0..m.flex.n_modes {
            let w = m.flex.omega[i];
            e += 0.5 * (w * w * self.x[MQ + i].powi(2) + self.x[MQD + i].powi(2));
        }
        if let (Some(tp), Some(pm)) = (&m.twist, &cache.pair) {
            e += tp.energy(pm.phi);
        }
        e
    }

    /// Driveline reaction check at the current state (tests): (engine unit, driven final
    /// drive, other final drive) reaction torques and the torques on the crank and the four
    /// half shafts, chassis axes.
    #[cfg(test)]
    fn drive_reactions(&self, c: &Controls) -> EvalOut {
        let inp = self.inputs(c);
        let mut dx = [0.0; N_X];
        let mut out = EvalOut::default();
        let mut cache = self.cache;
        self.model.eval(&self.x, &inp, &mut cache, &mut dx, Some(&mut out)).expect("eval");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CarFile;

    /// Driveline reactions close: the torques the engine unit and the final drive
    /// housings put on the body (or, for a live axle, on the axle) plus the torques on
    /// the rotating parts (crank: combustion and clutch; each wheel's half shaft) sum to
    /// zero, as internal torques must (the gear trains between them are massless). Checked
    /// driving, for the front-drive hatchback with the lever out and in (rear final drive
    /// in the axle), for the roadster (final drive on the body) and for the hatchback with a centre
    /// differential. Tolerance 1e-9 Nm relative to the largest term.
    #[test]
    fn driveline_reaction_torques_close() {
        let cases: [(&str, CarParams, bool); 5] = [
            ("il Camoscio, lever out", CarFile::of_the_repository("camoscio").params(), false),
            ("il Camoscio, lever in", CarFile::of_the_repository("camoscio").params(), true),
            ("la Scheggia", CarFile::of_the_repository("scheggia").params(), false),
            // Transaxle on the body, engine behind the axle, crank along +X.
            ("la Piera", CarFile::of_the_repository("piera").params(), false),
            // Engine across, a centre differential and a propeller shaft to the rear.
            ("la Grintosa", CarFile::of_the_repository("grintosa").params(), false),
        ];
        for (name, p, lever) in cases {
            let mut car = Car::new(p);
            car.set_transfer(lever);
            if name.starts_with("il Camoscio") {
                assert!(matches!(car.model.finals[1], Some(FinalInst { reaction: Reaction::Axle(_), .. })));
            }
            let c = Controls { throttle: 0.7, steer: 0.4, ..Default::default() };
            for step in 0..3000 {
                car.step(0.001, &c);
                if step % 500 != 499 {
                    continue;
                }
                let out = car.drive_reactions(&c);
                let (r, rot) = (out.reactions, out.rotating);
                let sum: Vector3<f64> = r.iter().chain(rot.iter()).sum();
                let scale = r.iter().chain(rot.iter()).map(|v| v.norm()).fold(1.0, f64::max);
                println!(
                    "{name}: engine unit {:.1?} driven final {:.1?} other final {:.1?} crank {:.1?} sum {:.2e} (largest {:.0} Nm)",
                    r[0].as_slice(),
                    r[1].as_slice(),
                    r[2].as_slice(),
                    rot[0].as_slice(),
                    sum.norm(),
                    scale
                );
                assert!(sum.norm() < 1e-9 * scale, "{name}: {sum:?}");
                let drive = &car.model.p.drive;
                let other_final = drive.transfer.as_ref().filter(|_| lever).map(|t| t.final_drive).or(drive.centre.as_ref().map(|c| c.final_drive));
                if let Some(other_final) = other_final {
                    assert!(r[2].norm() > 1.0, "rear final drive carries no torque");
                    // The propeller shaft's sense: the power it delivers to the rear final
                    // drive (its input torque times its speed, final ratio times the
                    // carrier's) is positive while the rear wheels are driven and covers
                    // the power the rear half shafts take, the rest being the final
                    // drive's spin loss. A shaft torque of the wrong sense (in the housing
                    // reaction and the engine unit alike, which the sum above would not
                    // see) fails this.
                    let spin = [2, 3].map(|w| car.x[SPIN + w]);
                    let p_shaft = out.t_in[1] * other_final * 0.5 * (spin[0] + spin[1]);
                    let p_wheels = out.halfshaft[2] * spin[0] + out.halfshaft[3] * spin[1];
                    // (A torque-sensing differential gives the slower wheel more and turns the difference into heat.)
                    let heat = 0.5 * (out.halfshaft[3] - out.halfshaft[2]) * (spin[0] - spin[1]);
                    let lost = p_shaft - p_wheels - heat;
                    println!("{name}: propeller shaft {p_shaft:.0} W, rear half shafts {p_wheels:.0} W, the differential's heat {heat:.0} W, lost {lost:.0} W");
                    assert!(heat > -1e-6 * scale, "a differential that drives itself: {heat}");
                    if p_wheels > 100.0 {
                        assert!(lost >= -1e-6 && (drive.centre.is_some() || lost < 0.1 * p_shaft), "{p_shaft} {p_wheels} {heat}");
                    }
                    if let Some(centre) = &drive.centre {
                        // Behind a centre differential the gears' loss is taken at the wheels of both axles by their shares: the rear's share of it
                        // and its final drive's spin loss are all that is lost here.
                        // (To 1 % of the shaft's power: the solver's one correction step takes the loss of the torque passed without it.)
                        let (line, turning) = (&car.model.p.driveline, 0.5 * (spin[0] + spin[1]));
                        let geared = car.engine_ratio(car.gear()).unwrap_or(0.0) * out.tele.clutch_torque;
                        let gears = (1.0 - line.efficiency(car.gear())) * (1.0 - centre.driven_share) * geared.abs() * turning.tanh();
                        let want = (gears + line.spin_loss * turning) * turning;
                        println!("{name}: lost {lost:.1} W, by the file's figures {want:.1} W");
                        assert!((lost - want).abs() < 0.01 * p_shaft.abs() + 1.0, "{lost} {want}");
                    }
                }
            }
        }
    }

    /// Behind a centre differential the clutch and the throttle blip go by what the gearbox turns, the mean of both axles by its
    /// shares: with the front wheels fast and the rear slow about the same mean, the slipping clutch passes the same torque and the
    /// blip opens the throttle as far as with all four alike.
    #[test]
    fn the_clutch_follows_both_axles_of_a_centre_differential() {
        let mut car = Car::new(CarFile::of_the_repository("grintosa").params());
        let share = car.model.p.drive.centre.as_ref().expect("a centre differential").driven_share;
        assert_eq!(car.model.driven_axle, 0);
        let ratio = car.engine_ratio(1).expect("first gear");
        // The gearbox's input at 1500 rpm and the engine 500 above: the automatic clutch slips, part closed.
        let mean = 1500.0 * RPM_TO_RADS / ratio;
        car.x[ENG] = 2000.0 * RPM_TO_RADS;
        car.gearbox.clutch_locked = false;
        // The clutch's torque, and the manifold's rate in a blip for 2100 rpm at the gearbox's input.
        let mut with = |apart: f64| {
            for (w, omega) in [mean * (1.0 + (1.0 - share) * apart), mean * (1.0 - share * apart)].into_iter().enumerate() {
                car.x[SPIN + 2 * w..SPIN + 2 * w + 2].fill(omega);
            }
            let mut inp = car.inputs(&Controls::default());
            inp.ratio = Some(ratio);
            inp.blip_ratio = Some(1.4 * ratio);
            let (mut dx, mut out, mut cache) = ([0.0; N_X], EvalOut::default(), car.cache);
            let _ = car.model.eval(&car.x, &inp, &mut cache, &mut dx, Some(&mut out));
            (out.tele.clutch_torque, dx[MAN])
        };
        let (alike, spread) = (with(0.0), with(0.3));
        println!("wheels alike {alike:?}, axles 30 % apart {spread:?}");
        let full = car.model.p.driveline.clutch_capacity;
        assert!(alike.0.abs() > 0.02 * full && alike.0.abs() < 0.98 * full, "part closed: {alike:?} of {full}");
        assert!((alike.0 - spread.0).abs() < 1e-6 * full && (alike.1 - spread.1).abs() < 1e-9, "{alike:?} {spread:?}");
    }

    /// Reverse goes by the same shaft: with the front wheels still and the rear ones spinning it turns, and with the axles fast and slow
    /// about one mean it turns as with all four alike.
    #[test]
    fn reverse_goes_by_both_axles_of_a_centre_differential() {
        let mut car = Car::new(CarFile::of_the_repository("grintosa").params());
        let share = car.model.p.drive.centre.as_ref().expect("a centre differential").driven_share;
        let line = car.model.p.driveline.clone();
        let mut shaft = |front: f64, rear: f64| {
            car.x[SPIN..SPIN + 2].fill(front);
            car.x[SPIN + 2..SPIN + 4].fill(rear);
            car.output_forward()
        };
        let stuck = shaft(0.0, 20.0);
        assert!((stuck.shaft - (1.0 - share) * 20.0 * line.final_drive).abs() < 1e-9, "{}", stuck.shaft);
        assert!(!line.reverse_meshes(stuck));
        assert!((shaft(5.0 + (1.0 - share), 5.0 - share).shaft - shaft(5.0, 5.0).shaft).abs() < 1e-9);
    }

    /// The low range reaches every part of the driveline. With the steered live axle's test car in
    /// first and its front wheels turned, the four half shafts together carry the overall ratio
    /// times the clutch's torque, less the final drives' spin loss: exactly, with lossless
    /// gears, in high and in low. With the file's efficiencies they carry less by those, to
    /// 1.5 % (the mesh loss is a fraction of the torque the clutch would pass without it:
    /// `solve_rotation`'s one correction step). The reactions of the engine unit and of both
    /// live axles' housings close.
    #[test]
    fn low_range_reaches_every_part_of_the_driveline() {
        let text = include_str!("../tests/data/steered-axle.ron");
        let from_file = CarFile::read("steered-axle.ron", text).unwrap_or_else(|e| panic!("{e}")).params();
        let c = Controls { throttle: 0.5, steer: 0.6, ..Default::default() };
        for lossless in [true, false] {
            let mut p = from_file.clone();
            if lossless {
                p.driveline.efficiency_indirect = 1.0;
                p.drive.transfer.as_mut().unwrap().low_range.as_mut().unwrap().efficiency = 1.0;
            }
            for (place, low, loss) in [(TransferPlace::High4, 1.0, 0.92), (TransferPlace::Low4, 2.6, 0.92 * 0.97)] {
                let overall = 4.03 * 3.31 * low;
                let mut car = Car::new(p.clone());
                car.set_transfer_place(place);
                car.set_motion(Vector3::new(150.0 / overall * 0.36, 0.0, 0.0), Vector3::zeros());
                for _ in 0..500 {
                    car.step(0.001, &c);
                }
                let out = car.drive_reactions(&c);
                let sum: Vector3<f64> = out.reactions.iter().chain(out.rotating.iter()).sum();
                let scale = out.reactions.iter().chain(out.rotating.iter()).map(|v| v.norm()).fold(1.0, f64::max);
                assert!(sum.norm() < 1e-9 * scale, "{place:?}: {sum:?}");
                let clutch = out.tele.clutch_torque;
                let shafts: f64 = out.halfshaft.iter().sum();
                let drag = p.driveline.spin_loss * 0.5 * car.x[SPIN..SPIN + 4].iter().sum::<f64>();
                let got = (shafts + drag) / (overall * clutch);
                println!("{place:?}, lossless {lossless}: clutch {clutch:.1} Nm, half shafts {shafts:.1} Nm, {got:.6} of the ratio times it");
                assert!(clutch > 20.0);
                let input = overall * 0.5 * (car.x[SPIN + 2] + car.x[SPIN + 3]);
                assert!((car.x[ENG] - input).abs() < 0.5, "the clutch is not closed at this ratio: {} {input}", car.x[ENG]);
                if lossless {
                    assert!((got - 1.0).abs() < 1e-9, "{place:?}: {got}");
                } else {
                    assert!((got / loss - 1.0).abs() < 0.015, "{place:?}: {got} {loss}");
                }
            }
        }
    }

    /// Every wheel must be stopped by its coil-over's droop stop well before the linkage
    /// reaches its kinematic limit, where the wheel-height coordinate is singular and the
    /// pose solve has no solution (a car that crossed it integrated to NaN: rolled off a
    /// bridge, a tyre loaded with the car on its side pulled the de Dion to that limit).
    /// Criterion: quasi-static work the stop absorbs between first contact and the limit
    /// exceeds the whole car's kinetic energy at 12 m/s. With the former linear droop
    /// stop it was ~10 kJ per wheel.
    #[test]
    fn droop_stop_absorbs_a_hard_landing_before_the_linkage_limit() {
        let car = Car::new(CarFile::of_the_repository("scheggia").params());
        let m = &car.model;
        let x = [0.0; N_X];
        let mut cache = car.cache;
        let (kins0, ends, ppos, _) = m.kinematics(&x, (0.0, 0.0, 0.0), &mut cache);
        let mass = m.m_s + m.asm[..m.n_asm].iter().map(|a| a.mass).sum::<f64>();
        let energy = 0.5 * mass * 12.0 * 12.0;
        for (i, sp) in m.springs[..4].iter().enumerate() {
            let def = &m.asm[sp.asm];
            let j = m.wheels[i].coord;
            let det0 = kins0[sp.asm].jac.determinant();
            let mut pose = cache.poses[sp.asm];
            let coil = |k: &Kinematics| ((k.pose.p + k.rot * sp.body) - ppos[sp.pickup]).norm();
            let (mut work, mut len_prev, mut f_prev) = (0.0, sp.design_length, 0.0);
            let mut limit = None;
            for n in 1..1000 {
                let mut s = [0.0; 2];
                s[j] = -0.001 * n as f64;
                let k = def.kinematics(&ends[sp.asm], &s, &[0.0; 2], &mut pose);
                if !k.ok || k.jac.determinant() * det0 < 0.0 {
                    limit = Some(-s[j]);
                    break;
                }
                let len = coil(&k);
                let f = (-m.p.coilover(sp.axle).force(sp.free_length, sp.design_length, len, 0.0)).max(0.0);
                work += 0.5 * (f + f_prev) * (len - len_prev);
                len_prev = len;
                f_prev = f;
            }
            let limit = limit.expect("no kinematic limit found within 1 m of droop");
            assert!(
                work > energy,
                "spring {i}: droop stop absorbs {:.1} kJ before the linkage limit at {limit:.3} m droop, car KE at 12 m/s is {:.1} kJ",
                work / 1e3,
                energy / 1e3
            );
        }
    }
}
