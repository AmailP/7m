//! Whole-car model: flat state vector, derivative evaluation, RK4 stepping and the public
//! API used by the app.

use crate::chassis::{quat_derivative, FlexTable, NodeSet, MAX_FLEX, MAX_PICKUPS};
use crate::driveline::{auto_clutch_fraction, solve_rotation, Gearbox, RotInput};
use crate::engine::RPM_TO_RADS;
use crate::frame::{FrameModel, Tube};
use crate::integrate::rk4_step;
use crate::params::{CarParams, CoilOver};
use crate::suspension::{
    assembly_dynamics, build_assembly, static_spring_forces, AssemblyDef, ChassisEnds, ChassisMotion, Kinematics, Pose,

};
use crate::terrain::{Flat, Terrain};
use crate::tyre::{angle_wrap, TyreInput, TyreParams};
use std::sync::Arc;
use nalgebra::{
    Isometry3, Matrix3, Matrix4, Matrix6, Point3, Quaternion, Rotation3, Translation3, UnitQuaternion, Vector3, Vector4,
    Vector6,
};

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
/// Length of the flat state vector.
pub const STATE_LEN: usize = MQD + MAX_FLEX;
type State = [f64; STATE_LEN];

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
    /// Wheel travel from design ride height [m], positive = bump.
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
    /// Accelerometer at the sprung CG in chassis axes [g] (at rest vert = +1).
    pub long_g: f64,
    pub lat_g: f64,
    pub vert_g: f64,
    /// Yaw rate about chassis Y [rad/s], positive turning left.
    pub yaw_rate: f64,
    pub wheels: [WheelTelemetry; 4],
    /// Steering-wheel torque from the tie-rod forces [Nm].
    pub rack_torque: f64,
    /// Rack displacement [m].
    pub rack: f64,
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
    /// LSD locking torque transferred from RR to RL [Nm] (positive: RL driven harder).
    pub lsd_torque: f64,
    /// Mean front road-wheel steer angle relative to the chassis [rad], positive left.
    pub road_wheel_angle: f64,
    /// Coil-over compression from its design length [m], positive = bump, per unit (FL,
    /// FR, RL, RR). The bump rubber touches at `bump_gap`, the droop stop at `-droop_gap`.
    pub coil_defl: [f64; 4],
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
    /// Whole-car CG (design).
    pub cg: Vector3<f64>,
    /// Corner loads used to set the perches [N] (FL, FR, RL, RR).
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
    /// Coil-over motion ratios dL/ds (FL, FR, RL heave, RR heave).
    pub motion_ratio: [f64; 4],
    /// Ride wheel rates [N/m] and ride frequencies [Hz] per axle (front, rear).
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
    peak: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
struct SpringInst {
    asm: usize,
    body: Vector3<f64>,
    pickup: usize,
    free_length: f64,
    design_length: f64,
    front: bool,
}

#[derive(Clone, Copy, Debug)]
struct Cache {
    poses: [Pose; 3],
}

#[derive(Clone, Copy, Debug)]
struct Inputs {
    /// Permanent set of each wheel's suspension after a load above `RIM_MAX` [m].
    collapse: [f64; 4],
    /// Permanent crush of each body contact point after a load above `UNDER_MAX` [m].
    under_set: [f64; MAX_UNDER],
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
    ext_force: Vector3<f64>,
    ext_moment: Vector3<f64>,
}

/// Underbody penalty contact: stiffness [N/m] and damping [N s/m] per point (local crush
/// of a steel tube / sump on asphalt), sliding friction and its regularisation speed.
const UNDER_K: f64 = 3.0e5;
const UNDER_C: f64 = 3.0e3;
const UNDER_MU: f64 = 0.5;
const UNDER_V0: f64 = 0.05;
/// Largest normal force one body contact point passes into the frame [N]: the crush
/// strength of a frame node (tube junction, sump) bearing on the ground. A harder hit
/// crushes the node, a permanent set (`Car::under_set`) that is not given back, as the
/// rim's `RIM_MAX`. Without it a tumbling car landing on a few nodes put 300 kN into the
/// linear modal frame: 77 deg of frame twist, the suspension pickups carried with it
/// and the linkage driven past its kinematic limit with the coil-overs barely moved.
const UNDER_MAX: f64 = 20.0e3;

/// Tyre deflection at which the carcass bottoms out and the rim bears [m] (about 85% of
/// the 185/55R13 section height), and the rim's contact stiffness [N/m] and damping
/// [N s/m] (a steel rim flange crushing on asphalt).
const RIM_PEN: f64 = 0.085;
const RIM_K: f64 = 1.0e6;
const RIM_C: f64 = 3.0e3;
/// Sliding friction of the rim on the ground.
const RIM_MU: f64 = 0.5;
/// Largest force the rim passes to the suspension [N] (with the tyre's own, at most
/// about 70 kN on a wheel, 45 times its static load): a harder hit bends the
/// suspension (wishbones, upright, de Dion tube), a permanent set (`Car::collapse`)
/// that is not given back. Without it the linear frame and linkage took hundreds of
/// kN on one wheel (a car rolled onto a wheel at 185 km/h: 260 kN, 69 deg of frame
/// twist) and were driven to the linkage's kinematic limit.
const RIM_MAX: f64 = 50.0e3;

/// Camber [deg] over which the tread model hands over to sidewall sliding (see eval),
/// and the regularisation speed of that sliding friction [m/s].
const SIDE_GAMMA_DEG: [f64; 2] = [35.0, 55.0];
const SIDE_V0: f64 = 0.1;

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
/// underbody, and the upper frame for a car on its side or roof.
const MAX_UNDER: usize = 40;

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
}

struct Model {
    p: CarParams,
    terrain: Arc<dyn Terrain>,
    env: [EnvTable; 2],
    under: [(usize, Vector3<f64>); MAX_UNDER],
    n_under: usize,
    frame: FrameModel,
    flex: FlexTable,
    asm: [AssemblyDef; 3],
    springs: [SpringInst; 4],
    wheels: [WheelDef; 4],
    arb_set: NodeSet,
    engine_set: NodeSet,
    diff_set: NodeSet,
    m_s: f64,
    i_s: Matrix3<f64>,
    r_cg: Vector3<f64>,
    twist_coef: [f64; MAX_FLEX],
}

/// Diagnostics shared by all evaluations of one call.
struct EvalOut {
    tele: Telemetry,
    /// Rim penetration per wheel beyond bottoming, before the wheel's collapse [m].
    rim_pen: [f64; 4],
    /// Ground penetration per body contact point, before its crush [m].
    under_pen: [f64; MAX_UNDER],
}

impl Default for EvalOut {
    fn default() -> Self {
        EvalOut { tele: Telemetry::default(), rim_pen: [0.0; 4], under_pen: [0.0; MAX_UNDER] }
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
    fn contact(&self, front: bool, c: &Vector3<f64>, a: &Vector3<f64>, d: &Vector3<f64>) -> Contact {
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
        for j in 0..N_ST {
            let off = (j as f64 - 1.0) * tyre.width / 3.0;
            let hub = c + a * off;
            match flat {
                Some(h) => {
                    if d.y < -1e-3 {
                        dj[j] = (r - (hub.y - h) / -d.y).max(0.0);
                    }
                    psi[j] = -d;
                }
                None => {
                    let g0 = hub.y - self.terrain.height_near(hub.x, hub.z, hub.y);
                    let mut f = Vector3::zeros();
                    for i in 0..N_EL {
                        let u = d * env.cos[i] + ef * env.sin[i];
                        let del = self.ray(&hub, &u, r, g0);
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
        if sum <= 0.0 {
            return Contact { pen: 0.0, normal: up, point: c + d * r };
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
            return Contact { pen: 0.0, normal: up, point: c + d * r };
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
        Contact { pen, normal: n, point }
    }

    fn tyre(&self, front: bool) -> &TyreParams {
        if front {
            &self.p.tyre_front
        } else {
            &self.p.tyre_rear
        }
    }

    fn coilover(&self, front: bool) -> &CoilOver {
        if front {
            &self.p.front_coilover
        } else {
            &self.p.rear_coilover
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
        let def = &self.asm[a];
        let mut e = ChassisEnds::default();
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

    fn coords(&self, a: usize, x: &State) -> ([f64; 2], [f64; 2]) {
        match a {
            0 => ([x[S], 0.0], [x[SD], 0.0]),
            1 => ([x[S + 1], 0.0], [x[SD + 1], 0.0]),
            _ => ([x[S + 2], x[S + 3]], [x[SD + 2], x[SD + 3]]),
        }
    }

    fn rack_motion(&self, x: &State, inp: &Inputs) -> (f64, f64, f64) {
        let tau = self.p.steering.tau;
        let rv = (inp.rack_cmd - x[RACK]) / tau;
        (x[RACK], rv, -rv / tau)
    }

    /// All kinematics at a state (positions/velocities), used by eval and the getters.
    fn kinematics(&self, x: &State, inp_rack: (f64, f64, f64), cache: &mut Cache) -> ([Kinematics; 3], [ChassisEnds; 3], [Vector3<f64>; MAX_PICKUPS], [Vector3<f64>; MAX_PICKUPS]) {
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        self.flex.deform(&x[MQ..MQ + MAX_FLEX], &x[MQD..MQD + MAX_FLEX], &mut ppos, &mut pvel);
        let ends: [ChassisEnds; 3] = std::array::from_fn(|a| self.ends(a, &ppos, &pvel, inp_rack));
        let kins: [Kinematics; 3] = std::array::from_fn(|a| {
            let (s, sd) = self.coords(a, x);
            self.asm[a].kinematics(&ends[a], &s, &sd, &mut cache.poses[a])
        });
        (kins, ends, ppos, pvel)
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
        if let Some(a) = (0..3).find(|&a| !kins[a].ok) {
            dx.fill(0.0);
            return Err(Fault::Linkage(a));
        }

        // Chassis wrench accumulators (about sprung CG, chassis axes) and pickup forces.
        let mut fc = g_c * self.m_s;
        let mut mc = Vector3::zeros();
        let mut node_f = [Vector3::zeros(); MAX_PICKUPS];
        let mut asm_w = [Vector6::<f64>::zeros(); 3];
        for a in 0..3 {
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
        let mut tyre_f_c = [Vector3::zeros(); 4];
        let mut tyre_m_c = [Vector3::zeros(); 4];
        let mut tyre_p_c = [Vector3::zeros(); 4];
        let mut dex = [0.0; 4];
        let mut dey = [0.0; 4];
        let mut wt = [crate::car::WheelTelemetry::default(); 4];
        let mut rim_pen = [0.0; 4];
        for w in 0..4 {
            let wd = &self.wheels[w];
            let k = &kins[wd.asm];
            let tyre = self.tyre(wd.front);
            let rw = k.rw[wd.coord];
            let c_c = k.pose.p + rw;
            let v_rel = k.v + k.w.cross(&rw);
            let a_c = k.rot * wd.axis;
            wheel_axis_c[w] = a_c;
            let c_w = pos + rot * (c_c - r_cg);
            let v_cw = vel + rot * (om.cross(&(c_c - r_cg)) + v_rel);
            let w_abs_w = rot * (om + k.w);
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
            if dn > 1e-6 && a_w.cross(&up).norm() > 1e-6 {
                let d = dproj / dn;
                let ct = self.contact(wd.front, &c_w, &a_w, &d);
                let n = ct.normal;
                normal = n;
                pg = ct.point;
                let pen = ct.pen;
                let v_p = v_cw + w_abs_w.cross(&(pg - c_w));
                // The carcass bottoms out (rim on the ground through the sidewall) at
                // RIM_PEN; deeper, the rim itself bears, as a stiff sliding contact.
                let pen_t = pen.min(RIM_PEN);
                let mut f_rim = 0.0;
                if pen > 0.0 {
                    fz = (tyre.k_radial * pen_t - tyre.c_radial * v_p.dot(&n)).max(0.0);
                    rim_pen[w] = (pen - RIM_PEN).max(0.0);
                    let pr = rim_pen[w] - inp.collapse[w];
                    if pr > 0.0 {
                        f_rim = (RIM_K * pr - RIM_C * v_p.dot(&n)).clamp(0.0, RIM_MAX);
                    }
                }
                let f = a_w.cross(&n).normalize();
                let l = f.cross(&n);
                let vx = v_p.dot(&f);
                let vy = v_p.dot(&l);
                let r_e = tyre.radius - pen_t.max(0.0) / 3.0;
                let vsx = vx - spin * r_e;
                let gamma = a_w.dot(&n).clamp(-1.0, 1.0).asin();
                let mu = self.terrain.mu_near(pg.x, pg.z, pg.y);
                let o = tyre.transient(&TyreInput { fz, vx, vsx, vsy: vy, gamma, ex: x[EX + w], ey: x[EY + w], mu });
                // A wheel tilted far over (car on its side or roof) bears on its sidewall
                // and rim, where the tread model does not hold (its camber thrust and
                // aligning moment, the latter then nearly about the wheel's own axis,
                // would spin the wheel up out of nothing). There the tread forces fade
                // out into plain sliding friction against the hub's motion at the
                // contact point, which does no work on the wheel spin.
                let side = side_weight(gamma);
                let vt = v_p - n * v_p.dot(&n);
                let f_slide = -vt * ((mu * side * fz + RIM_MU * f_rim) / (vt.norm_squared() + SIDE_V0 * SIDE_V0).sqrt());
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
            wt[w].terrain_height = self.terrain.height_near(c_w.x, c_w.z, c_w.y);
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

        // ---- Engine and driveline -----------------------------------------------------
        let eng = &p.engine;
        let dl = &p.driveline;
        let w_e = x[ENG];
        let manifold = x[MAN];
        let t_eng = eng.torque(w_e, manifold, inp.fuel);
        let carrier = 0.5 * (x[SPIN + 2] + x[SPIN + 3]);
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
        let bcap = [
            inp.brake * br.front_max + rr_cap[0],
            inp.brake * br.front_max + rr_cap[1],
            inp.brake * br.rear_max + inp.handbrake * br.handbrake_max + rr_cap[2],
            inp.brake * br.rear_max + inp.handbrake * br.handbrake_max + rr_cap[3],
        ];
        let rot_in = RotInput {
            omega: [w_e, x[SPIN], x[SPIN + 1], x[SPIN + 2], x[SPIN + 3]],
            inertia: [eng.inertia, self.wheels[0].inertia, self.wheels[1].inertia, self.wheels[2].inertia, self.wheels[3].inertia],
            torque: [t_eng, t_spin[0], t_spin[1], t_spin[2], t_spin[3]],
            ratio: inp.ratio,
            clutch_capacity: clutch_cap,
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
        // Reactions on the chassis: engine unit and differential housings.
        let e_crank = -Vector3::x();
        let tau_in = -ro.clutch;
        let t_engine_unit = e_crank * (-t_eng + (1.0 - inp.gbox_ratio) * tau_in);
        let t_diff = e_crank * (inp.gbox_ratio * tau_in) - wheel_axis_c[2] * ro.halfshaft[0] - wheel_axis_c[3] * ro.halfshaft[1];
        let gyro_e = -om.cross(&(e_crank * (eng.inertia * w_e)));
        mc += t_engine_unit + t_diff + gyro_e;
        self.engine_set.distribute(&Vector3::zeros(), &t_engine_unit, &r_cg, &mut node_f);
        self.diff_set.distribute(&Vector3::zeros(), &t_diff, &r_cg, &mut node_f);

        // ---- Tyre, brake and spin reactions on the assemblies --------------------------
        for w in 0..4 {
            let wd = &self.wheels[w];
            let k = &kins[wd.asm];
            let a_c = wheel_axis_c[w];
            let arm = tyre_p_c[w] - k.pose.p;
            let wa = om + k.w;
            let m = arm.cross(&tyre_f_c[w]) + tyre_m_c[w] - a_c * (t_spin[w] + ro.brake[w])
                - wa.cross(&a_c) * (wd.inertia * x[SPIN + w]);
            let aw = &mut asm_w[wd.asm];
            let f0 = aw.fixed_rows::<3>(0) + tyre_f_c[w];
            let m0 = aw.fixed_rows::<3>(3) + m;
            aw.fixed_rows_mut::<3>(0).copy_from(&f0);
            aw.fixed_rows_mut::<3>(3).copy_from(&m0);
        }

        // ---- Coil-overs ---------------------------------------------------------------
        let add_asm = |w: &mut Vector6<f64>, f: Vector3<f64>, r: Vector3<f64>| {
            let m = r.cross(&f);
            for i in 0..3 {
                w[i] += f[i];
                w[3 + i] += m[i];
            }
        };
        let mut coil_len = [0.0; 4];
        for (i, sp) in self.springs.iter().enumerate() {
            let k = &kins[sp.asm];
            let br = k.rot * sp.body;
            let pt = k.pose.p + br;
            let top = ppos[sp.pickup];
            let d = pt - top;
            let len = d.norm();
            let e = d / len;
            let ldot = e.dot(&(k.v + k.w.cross(&br) - pvel[sp.pickup]));
            let f = self.coilover(sp.front).force(sp.free_length, sp.design_length, len, ldot);
            coil_len[i] = len;
            add_asm(&mut asm_w[sp.asm], e * f, br);
            fc -= e * f;
            mc += (top - r_cg).cross(&(-e * f));
            node_f[sp.pickup] -= e * f;
        }
        // Front anti-roll bar: ideal torsion element on wheel-centre travel difference.
        {
            let farb = p.front_arb * (x[S] - x[S + 1]);
            let fl = -up * farb;
            let rw0 = kins[0].rw[0];
            let rw1 = kins[1].rw[0];
            add_asm(&mut asm_w[0], fl, rw0);
            add_asm(&mut asm_w[1], -fl, rw1);
            let c0 = kins[0].pose.p + rw0;
            let c1 = kins[1].pose.p + rw1;
            let m = (c0 - r_cg).cross(&(-fl)) + (c1 - r_cg).cross(&fl);
            mc += m;
            self.arb_set.distribute(&Vector3::zeros(), &m, &r_cg, &mut node_f);
        }

        // ---- Underbody contact: frame nodes as penalty points against the terrain -------
        let mut under_fn = 0.0;
        let mut under_pen = [0.0; MAX_UNDER];
        for (i, &(idx, off)) in self.under[..self.n_under].iter().enumerate() {
            let rc = ppos[idx] + off;
            let pw = pos + rot * (rc - r_cg);
            let h = self.terrain.height_near(pw.x, pw.z, pw.y);
            let pen = h - pw.y;
            if pen <= 0.0 {
                continue;
            }
            under_pen[i] = pen;
            let pen = pen - inp.under_set[i];
            if pen <= 0.0 {
                continue;
            }
            let vw = vel + rot * (om.cross(&(rc - r_cg)) + pvel[idx]);
            let f_n = (UNDER_K * pen - UNDER_C * vw.y).clamp(0.0, UNDER_MAX);
            let vh = Vector3::new(vw.x, 0.0, vw.z);
            let ft = -vh * (UNDER_MU * f_n / (vh.norm_squared() + UNDER_V0 * UNDER_V0).sqrt());
            let f_world = Vector3::new(ft.x, f_n, ft.z);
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

        // ---- Assembly force solves and the coupled chassis equation --------------------
        let mut dyns = [crate::suspension::AssemblyDynamics { x0: Vector6::zeros(), x1: Matrix6::zeros() }; 3];
        let mut g_l1 = Matrix6::zeros();
        let mut g_l0 = Vector6::zeros();
        for a in 0..3 {
            let def = &self.asm[a];
            let k = &kins[a];
            let motion = ChassisMotion { omega: om, r_cg: k.pose.p - r_cg };
            let Some(d) = assembly_dynamics(def, k, &ends[a], &motion, &asm_w[a]) else {
                dx.fill(0.0);
                return Err(Fault::Singular);
            };
            dyns[a] = d;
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
        let Some(acc) = (mcm - g_l1).lu().solve(&rhs) else {
            dx.fill(0.0);
            return Err(Fault::Singular);
        };
        let a_cg = Vector3::new(acc[0], acc[1], acc[2]);
        let alpha = Vector3::new(acc[3], acc[4], acc[5]);

        let mut sdd = [0.0; 4];
        let mut rack_force = 0.0;
        for a in 0..3 {
            let def = &self.asm[a];
            let xs = dyns[a].x0 + dyns[a].x1 * acc;
            for l in 0..def.n_links {
                let f = kins[a].u[l] * xs[l];
                node_f[def.links[l].pickup] += f;
                if def.links[l].rack {
                    rack_force += f.z;
                }
            }
            match a {
                0 => sdd[0] = xs[def.n_links],
                1 => sdd[1] = xs[def.n_links],
                _ => {
                    sdd[2] = xs[def.n_links];
                    sdd[3] = xs[def.n_links + 1];
                }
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
        for m in 0..self.flex.n_modes {
            let w = self.flex.omega[m];
            dx[MQ + m] = x[MQD + m];
            dx[MQD + m] = fm[m] - 2.0 * zeta * w * x[MQD + m] - w * w * x[MQ + m];
        }

        if let Some(o) = out {
            o.rim_pen = rim_pen;
            o.under_pen = under_pen;
            let t = &mut o.tele;
            let spec = (a_cg - g_c) / g;
            t.speed = (rot_t * vel).x;
            t.rpm = w_e / RPM_TO_RADS;
            t.throttle_actual = manifold;
            t.engine_torque = t_eng;
            t.long_g = spec.x;
            t.vert_g = spec.y;
            t.lat_g = spec.z;
            t.yaw_rate = om.y;
            t.wheels = wt;
            t.rack_torque = rack_force * p.steering.rack_per_rad;
            t.rack = x[RACK];
            t.n_modes = self.flex.n_modes;
            let mut twist = 0.0;
            for m in 0..MAX_FLEX {
                t.modal[m] = x[MQ + m];
                twist += self.twist_coef[m] * x[MQ + m];
            }
            t.frame_twist_deg = twist;
            t.clutch_slip = ro.clutch_slip / RPM_TO_RADS;
            t.clutch_torque = -ro.clutch;
            t.lsd_torque = ro.lsd;
            t.underbody_force = under_fn;
            let head = |a: &Vector3<f64>| {
                let f = a.cross(&up);
                (-f.z).atan2(f.x)
            };
            t.road_wheel_angle = 0.5 * (head(&wheel_axis_c[0]) + head(&wheel_axis_c[1]));
            for (i, sp) in self.springs.iter().enumerate() {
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

/// Why `Car::step` refused a step. The car keeps the state it had before that step and
/// stays frozen there (further steps do nothing) until it is reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A suspension linkage has no regular pose (travel beyond its kinematic limit);
    /// assembly 0 front left, 1 front right, 2 rear.
    Linkage(usize),
    /// A singular force balance (assembly or chassis equation).
    Singular,
    /// A non-finite value in the state, the applied forces or the state derivative.
    NonFinite,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Linkage(a) => write!(f, "suspension linkage {} beyond its kinematic limit", ["front left", "front right", "rear"][(*a).min(2)]),
            Fault::Singular => write!(f, "singular force balance"),
            Fault::NonFinite => write!(f, "non-finite state"),
        }
    }
}

/// The car. `step` is the only mutator of the physical state.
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
    /// (see `RIM_MAX`); cleared when the car is reset.
    collapse: [f64; 4],
    /// Permanent crush of each body contact point from ground loads above `UNDER_MAX`
    /// [m]; cleared when the car is reset.
    under_set: [f64; MAX_UNDER],
}

impl Car {
    /// Build the FEM frame, its modes, the suspension and drivetrain, set the spring
    /// perches for design ride height, and settle the car at rest on the ground.
    pub fn new(params: CarParams) -> Car {
        let frame = FrameModel::new(params.frame.clone(), &params.frame_params, params.n_flex.min(MAX_FLEX), params.flex_cap_hz);
        let mut flex = FlexTable::new(&frame);
        let def = &frame.def;
        let node = |name: &str| def.index(name);
        let side_name = |base: &str, right: bool| format!("{base}_{}", if right { "r" } else { "l" });
        let mirror = |v: Vector3<f64>, right: bool| if right { v } else { Vector3::new(v.x, v.y, -v.z) };

        // Front corners: assembly 0 = left, 1 = right.
        let fc = &params.front;
        let mut front_asm = Vec::new();
        for right in [false, true] {
            let mut pk = |base: &str| {
                let n = node(&side_name(base, right));
                (flex.add(&frame, n), frame.nodes[n].coords)
            };
            let lf = pk(&fc.lower_front_node);
            let lr = pk(&fc.lower_rear_node);
            let uf = pk(&fc.upper_front_node);
            let ur = pk(&fc.upper_rear_node);
            let rk = pk(&fc.rack_node);
            let z = Vector3::zeros();
            let pickups = [
                (lf.0, lf.1, z, false),
                (lr.0, lr.1, z, false),
                (uf.0, uf.1, z, false),
                (ur.0, ur.1, z, false),
                (rk.0, rk.1, mirror(fc.tie_rod_inner_offset, right), true),
            ];
            let lbj = mirror(fc.lower_ball_joint, right);
            let mut ubj_d = fc.upper_ball_joint;
            ubj_d.x -= (ubj_d.y - fc.lower_ball_joint.y) * fc.caster_adjust_deg.to_radians().tan();
            let ubj = mirror(ubj_d, right);
            let tro = mirror(fc.tie_rod_outer, right);
            let body = [lbj, lbj, ubj, ubj, tro];
            let wc = mirror(fc.wheel_centre, right);
            let asm = build_assembly(&pickups, &body, &[wc], mirror(fc.cg, right), fc.mass, Matrix3::from_diagonal(&fc.inertia));
            front_asm.push(asm);
        }
        // de Dion: coordinates [left, right].
        let rr = &params.rear;
        let ab_l = flex.add(&frame, node(&side_name(&rr.a_frame_node, false)));
        let ab_r = flex.add(&frame, node(&side_name(&rr.a_frame_node, true)));
        let ra_l = flex.add(&frame, node(&side_name(&rr.radius_arm_node, false)));
        let ra_r = flex.add(&frame, node(&side_name(&rr.radius_arm_node, true)));
        let z = Vector3::zeros();
        let pickups = [
            (ab_l, flex.r0[ab_l], z, false),
            (ab_r, flex.r0[ab_r], z, false),
            (ra_l, flex.r0[ra_l], z, false),
            (ra_r, flex.r0[ra_r], z, false),
        ];
        let body = [rr.a_frame_apex, rr.a_frame_apex, mirror(rr.radius_arm_body, false), mirror(rr.radius_arm_body, true)];
        let rear_asm = build_assembly(
            &pickups,
            &body,
            &[mirror(rr.wheel_centre, false), mirror(rr.wheel_centre, true)],
            rr.cg,
            rr.mass,
            Matrix3::from_diagonal(&rr.inertia),
        );
        let asm = [front_asm[0].clone(), front_asm[1].clone(), rear_asm];

        // Wheels.
        let wheel = |a: usize, coord: usize, right: bool, front: bool| {
            let side = if right { 1.0 } else { -1.0 };
            let (camber, toe) = if front {
                (fc.static_camber_deg, fc.static_toe_in_deg)
            } else {
                (rr.static_camber_deg, rr.static_toe_in_deg)
            };
            let rot_static = (Rotation3::from_axis_angle(&Vector3::y_axis(), side * toe.to_radians())
                * Rotation3::from_axis_angle(&Vector3::x_axis(), side * camber.to_radians()))
            .into_inner();
            let tyre = if front { &params.tyre_front } else { &params.tyre_rear };
            WheelDef {
                asm: a,
                coord,
                side,
                rot_static,
                axis: rot_static * -Vector3::z(),
                front,
                inertia: if front { params.driveline.wheel_inertia_front } else { params.driveline.wheel_inertia_rear },
                peak: tyre.peak_slips(tyre.fz0),
            }
        };
        let wheels = [wheel(0, 0, false, true), wheel(1, 0, true, true), wheel(2, 0, false, false), wheel(2, 1, true, false)];

        // Coil-overs.
        let spring = |a: usize, body_abs: Vector3<f64>, base: &str, right: bool, front: bool, flex: &mut FlexTable| {
            let n = node(&side_name(base, right));
            let pickup = flex.add(&frame, n);
            let design_length = (body_abs - frame.nodes[n].coords).norm();
            SpringInst { asm: a, body: body_abs - asm[a].cg0, pickup, free_length: design_length, design_length, front }
        };
        let mut springs = [
            spring(0, mirror(fc.lower_ball_joint, false), &fc.coilover_node, false, true, &mut flex),
            spring(1, mirror(fc.lower_ball_joint, true), &fc.coilover_node, true, true, &mut flex),
            spring(2, mirror(rr.coilover_body, false), &rr.coilover_node, false, false, &mut flex),
            spring(2, mirror(rr.coilover_body, true), &rr.coilover_node, true, false, &mut flex),
        ];

        // Reaction node sets.
        let set = |names: &[&str], flex: &mut FlexTable| {
            let ids: Vec<usize> = names.iter().map(|n| flex.add(&frame, node(n))).collect();
            NodeSet::new(flex, &ids)
        };
        let engine_set = set(&["EM_r", "EM_l", "TT_r", "TT_l", "LR_r", "LR_l"], &mut flex);
        let diff_set = set(&["D1_r", "D1_l", "D2_r", "D2_l"], &mut flex);
        let arb_set = set(&["LF_r", "LF_l", "LR_r", "LR_l"], &mut flex);

        // Frame twist per unit modal coordinate (deg), from coil-over top nodes.
        let mut twist_coef = [0.0; MAX_FLEX];
        {
            let (fr, fl) = (node("CT_r"), node("CT_l"));
            let (qr, ql) = (node("QT_r"), node("QT_l"));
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
        let m_u: f64 = asm.iter().map(|a| a.mass).sum();
        let total = m_s + m_u;
        let cg = (r_cg * m_s + asm.iter().map(|a| a.cg0 * a.mass).sum::<Vector3<f64>>()) / total;
        let wcs = [asm[0].cg0 + asm[0].wheel[0], asm[1].cg0 + asm[1].wheel[0], asm[2].cg0 + asm[2].wheel[0], asm[2].cg0 + asm[2].wheel[1]];
        let wt = total * g;
        let mm = Matrix4::new(
            1.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 1.0, //
            wcs[0].z, wcs[1].z, wcs[2].z, wcs[3].z, //
            1.0, 0.0, 0.0, 1.0,
        );
        let xf = 0.5 * (wcs[0].x + wcs[1].x);
        let xr = 0.5 * (wcs[2].x + wcs[3].x);
        let front_load = wt * (cg.x - xr) / (xf - xr);
        let rhs = Vector4::new(front_load, wt - front_load, wt * cg.z, params.cross_weight * wt);
        let loads = mm.lu().solve(&rhs).expect("corner loads");
        let design_loads = [loads[0], loads[1], loads[2], loads[3]];

        // ---- Spring perches: static solve per assembly at design pose -------------------
        let mut cache = Cache { poses: [asm[0].design_pose(), asm[1].design_pose(), asm[2].design_pose()] };
        let mut ppos = [Vector3::zeros(); MAX_PICKUPS];
        let mut pvel = [Vector3::zeros(); MAX_PICKUPS];
        flex.deform(&[0.0; MAX_FLEX], &[0.0; MAX_FLEX], &mut ppos, &mut pvel);
        let mut spring_preload = [0.0; 4];
        let mut motion_ratio = [0.0; 4];
        for a in 0..3 {
            let mut e = ChassisEnds::default();
            for k in 0..asm[a].n_links {
                e.pos[k] = ppos[asm[a].links[k].pickup] + asm[a].links[k].offset;
            }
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
            let dirs: Vec<Vector3<f64>> =
                sids.iter().map(|&i| (asm[a].cg0 + springs[i].body - ppos[springs[i].pickup]).normalize()).collect();
            let (_, fs) = static_spring_forces(&asm[a], &k, &pts, &dirs, &wrench);
            let tw = asm[a].coordinate_twists(&k);
            for (j, &i) in sids.iter().enumerate() {
                let co = if springs[i].front { &params.front_coilover } else { &params.rear_coilover };
                springs[i].free_length = springs[i].design_length + fs[j] / co.rate + co.perch_offset;
                spring_preload[i] = fs[j];
                // Motion ratio dL/ds for that wheel's heave (de Dion: both coordinates).
                let mut twist = Vector6::zeros();
                for c in 0..asm[a].n_coords {
                    twist += tw[c];
                }
                let v = Vector3::new(twist[0], twist[1], twist[2]) + Vector3::new(twist[3], twist[4], twist[5]).cross(&pts[j]);
                motion_ratio[i] = -dirs[j].dot(&v);
            }
        }
        // Front geometry characteristics (rigid frame, right corner).
        let mut front_toe_deg = [0.0; 3];
        let mut front_camber_deg = [0.0; 3];
        let angles = |rack: f64, s: f64| {
            let mut e = ChassisEnds::default();
            let a = &asm[1];
            for k in 0..a.n_links {
                e.pos[k] = ppos[a.links[k].pickup] + a.links[k].offset;
                if a.links[k].rack {
                    e.pos[k].z += rack;
                }
            }
            let mut pose = a.design_pose();
            let k = a.kinematics(&e, &[s, 0.0], &[0.0; 2], &mut pose);
            let axis = k.rot * wheels[1].axis;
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
        let full_lock_deg = -angles(params.steering.rack_travel, 0.0).0;
        let corner_mass = |i: usize, unsprung: f64| design_loads[i] / g - unsprung;
        let k_wf = params.front_coilover.rate * motion_ratio[0].powi(2);
        let k_wr = params.rear_coilover.rate * motion_ratio[2].powi(2);
        let mf = 0.5 * (corner_mass(0, fc.mass) + corner_mass(1, fc.mass));
        let mr = 0.5 * (corner_mass(2, rr.mass / 2.0) + corner_mass(3, rr.mass / 2.0));
        let tau = std::f64::consts::TAU;
        let info = CarInfo {
            total_mass: total,
            sprung_mass: m_s,
            unsprung_mass: m_u,
            sprung_cg: r_cg,
            sprung_inertia: i_s,
            cg,
            design_loads,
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

        // Body contact points: lowest frame nodes (bottom rails, nose, diff mounts) and the
        // sump/bellhousing, which hangs about 35 mm below the bottom rails; and the upper
        // frame (front and scuttle tops, cockpit top rails, roll hoop, rear tops), on which
        // a car on its side or roof rests (without them it would sink to its wheels).
        let mut under = [(0usize, Vector3::zeros()); MAX_UNDER];
        let mut n_under = 0;
        for (name, dy) in [
            ("NB", 0.0), ("LF", 0.0), ("EB", 0.0), ("SB", 0.0), ("CB", 0.0), ("BB", 0.0), ("AB", 0.0),
            ("TF", -0.035), ("MB", 0.0), ("D1", -0.04),
            ("CT", 0.0), ("SH", 0.0), ("ST", 0.0), ("CU", 0.0), ("BT", 0.0), ("HT", 0.0), ("QT", 0.0), ("ZT", 0.0),
        ] {
            for right in [false, true] {
                under[n_under] = (flex.add(&frame, node(&side_name(name, right))), Vector3::new(0.0, dy, 0.0));
                n_under += 1;
            }
        }
        let env = [EnvTable::new(params.tyre_front.radius), EnvTable::new(params.tyre_rear.radius)];

        let model = Box::new(Model {
            terrain: Arc::new(Flat::default()),
            env,
            under,
            n_under,
            p: params,
            frame,
            flex,
            asm,
            springs,
            wheels,
            arb_set,
            engine_set,
            diff_set,
            m_s,
            i_s,
            r_cg,
            twist_coef,
        });

        // ---- Initial state at design ride height, then settle -------------------------
        let mut x = [0.0; STATE_LEN];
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
            rest: [0.0; STATE_LEN],
            rest_cache: cache,
            info,
            fault: None,
            collapse: [0.0; 4],
            under_set: [0.0; MAX_UNDER],
        };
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
        let blip_ratio = if p.driveline.auto_blip { gb.blip_gear().and_then(|g| p.driveline.overall_ratio(g)) } else { None };
        Inputs {
            rack_cmd: c.steer.clamp(-1.0, 1.0) * p.steering.rack_travel,
            throttle: c.throttle.clamp(0.0, 1.0),
            brake: c.brake.clamp(0.0, 1.0),
            handbrake: c.handbrake.clamp(0.0, 1.0),
            clutch_pedal: c.clutch.clamp(0.0, 1.0),
            ratio: p.driveline.overall_ratio(gear),
            gbox_ratio: p.driveline.gearbox_ratio(gear),
            efficiency: p.driveline.efficiency(gear),
            shift_factor: gb.clutch_factor(),
            clutch_locked: gb.clutch_locked,
            fuel: gb.fuel(),
            blip_ratio,
            ext_force: self.ext_force,
            ext_moment: self.ext_moment,
            collapse: self.collapse,
            under_set: self.under_set,
        }
    }

    fn step_inputs_telemetry(&mut self) {
        let inp = self.inputs(&Controls::default());
        let mut dx = [0.0; STATE_LEN];
        let mut out = EvalOut::default();
        let mut cache = self.cache;
        let _ = self.model.eval(&self.x, &inp, &mut cache, &mut dx, Some(&mut out));
        self.telemetry = out.tele;
        self.telemetry.time = self.time;
        self.telemetry.gear = self.gearbox.gear;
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
            // A wheel loaded through its rim beyond RIM_MAX has bent its suspension: the
            // excess deflection is permanent (dissipated, not given back).
            for w in 0..4 {
                self.collapse[w] = self.collapse[w].max(out.rim_pen[w] - RIM_MAX / RIM_K);
            }
            for (set, pen) in self.under_set.iter_mut().zip(out.under_pen) {
                *set = set.max(pen - UNDER_MAX / UNDER_K);
            }
            // Renormalise the quaternion; wrap spin angles.
            let qn = (self.x[Q..Q + 4].iter().map(|v| v * v).sum::<f64>()).sqrt();
            for i in 0..4 {
                self.x[Q + i] /= qn;
                self.x[ANG + i] = angle_wrap(self.x[ANG + i]);
            }
            self.gearbox.update(&self.model.p.driveline, h);
            let dl = &self.model.p.driveline;
            let carrier = 0.5 * (self.x[SPIN + 2] + self.x[SPIN + 3]);
            let w_in = dl.overall_ratio(self.gearbox.gear).map(|r| r * carrier).unwrap_or(0.0);
            self.gearbox.update_clutch(dl, self.x[ENG], w_in, c.clutch);
            self.time += h;
        }
        self.ext_force = Vector3::zeros();
        self.ext_moment = Vector3::zeros();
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
        self.fault = None;
        self.collapse = [0.0; 4];
        self.under_set = [0.0; MAX_UNDER];
        self.gearbox = Gearbox::new(self.model.p.start_gear);
        self.ext_force = Vector3::zeros();
        self.ext_moment = Vector3::zeros();
        self.time = 0.0;
        self.step_inputs_telemetry();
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

    fn current_kinematics(&self) -> ([Kinematics; 3], [ChassisEnds; 3], [Vector3<f64>; MAX_PICKUPS]) {
        let mut cache = self.cache;
        let rack = (self.x[RACK], 0.0, 0.0);
        let (k, e, ppos, _) = self.model.kinematics(&self.x, rack, &mut cache);
        (k, e, ppos)
    }

    /// World pose of wheel `i` (0 FL, 1 FR, 2 RL, 3 RR): origin at the wheel centre, axes
    /// X forward, Y up, Z right in the wheel's own frame (spin is about −Z, positive
    /// rolling forward), including steer, camber and spin angle.
    pub fn wheel_pose(&self, i: usize) -> Isometry3<f64> {
        let (k, _, _) = self.current_kinematics();
        let wd = &self.model.wheels[i];
        let kin = &k[wd.asm];
        let chassis = self.chassis_pose();
        let c = kin.pose.p + kin.rw[wd.coord];
        let r_static = UnitQuaternion::from_matrix(&wd.rot_static);
        let spin = UnitQuaternion::from_axis_angle(&-Vector3::z_axis(), self.x[ANG + i]);
        let rot = chassis.rotation * kin.pose.q * r_static * spin;
        Isometry3::from_parts(Translation3::from(chassis * Point3::from(c)).into(), rot)
    }

    /// Suspension members as world segments (chassis end, assembly end): FL links (lower
    /// front, lower rear, upper front, upper rear, tie rod), FR links, de Dion links
    /// (A-frame left, A-frame right, radius arm left, radius arm right), then the four
    /// coil-overs (FL, FR, RL, RR; top first).
    pub fn links(&self, out: &mut Vec<(Point3<f64>, Point3<f64>)>) {
        let (k, e, ppos) = self.current_kinematics();
        let pose = self.chassis_pose();
        out.clear();
        for a in 0..3 {
            for l in 0..self.model.asm[a].n_links {
                let ce = Point3::from(e[a].pos[l]);
                let be = Point3::from(k[a].pose.p + k[a].r[l]);
                out.push((pose * ce, pose * be));
            }
        }
        for sp in &self.model.springs {
            let kin = &k[sp.asm];
            let top = Point3::from(ppos[sp.pickup]);
            let bot = Point3::from(kin.pose.p + kin.rot * sp.body);
            out.push((pose * top, pose * bot));
        }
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
        self.gearbox.neutral();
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
        probe.tyre_front = old.tyre_front.clone();
        probe.tyre_rear = old.tyre_rear.clone();
        probe.front_arb = old.front_arb;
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

    /// Swap in a new parameter set while driving. Parameters read every step (tyres,
    /// damper and bump-stop rates, ARB, engine, driveline/LSD, brakes, aero, steering) are
    /// swapped in place. Anything else (geometry, masses, springs and perches, cross weight,
    /// frame, alignment) rebuilds the model as `Car::new` does (FEM, modes, linkages,
    /// perches; ~100 ms) and carries the motion over: pose, velocities, wheel and engine
    /// speeds, gear and clutch latch, time; suspension, carcass and modal states are kept as
    /// deviations from the new rest state. On error the car is left unchanged.
    pub fn apply_params(&mut self, p: CarParams) -> Result<(), String> {
        let dbg = format!("{p:?}");
        if dbg.contains("NaN") || dbg.contains("inf") {
            return Err("parameters contain a non-finite number".into());
        }
        if p.max_step <= 0.0 || p.gravity <= 0.0 {
            return Err("max_step and gravity must be positive".into());
        }
        // Cheap path: only fields that the per-step evaluation reads directly changed.
        if !self.needs_rebuild(&p) {
            let saved = std::mem::replace(&mut self.model.p, p);
            if self.check_finite() {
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
        if !new.x.iter().all(|v| v.is_finite()) || new.velocity().norm() > 1e-2 || new.angular_velocity().norm() > 1e-2 {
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
        for k in (V..V + 6).chain(RACK..RACK + 1).chain(SPIN..SPIN + 8).chain(EX..EX + 8).chain(ENG..ENG + 2).chain(SD..SD + 4) {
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
        new.time = self.time;
        new.model.terrain = self.model.terrain.clone();
        if !new.check_finite() {
            return Err("carried-over state is not consistent with the new set-up".into());
        }
        new.step_inputs_telemetry();
        *self = new;
        Ok(())
    }

    fn check_finite(&self) -> bool {
        let inp = self.inputs(&Controls::default());
        let mut dx = [0.0; STATE_LEN];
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
        let dl = &self.model.p.driveline;
        if let Some(ratio) = dl.overall_ratio(self.gearbox.gear) {
            let carrier = 0.5 * (self.x[SPIN + 2] + self.x[SPIN + 3]);
            self.x[ENG] = (ratio * carrier).abs().max(self.model.p.engine.idle_rpm * RPM_TO_RADS);
            self.gearbox.clutch_locked = true;
        }
        self.step_inputs_telemetry();
    }

    /// Raw state vector (for diagnostics).
    pub fn state(&self) -> &[f64; STATE_LEN] {
        &self.x
    }

    /// Put the chassis frame origin at `origin` (world) with attitude `rot`, keeping the
    /// rest of the state (test scenarios: a car on its side or roof, airborne; set the
    /// motion after with `set_motion`). Clears a fault.
    pub fn set_pose(&mut self, origin: Vector3<f64>, rot: UnitQuaternion<f64>) {
        let cg = origin + rot * self.model.r_cg;
        self.x[P..P + 3].copy_from_slice(cg.as_slice());
        let q = rot.quaternion();
        (self.x[Q], self.x[Q + 1], self.x[Q + 2], self.x[Q + 3]) = (q.w, q.i, q.j, q.k);
        self.fault = None;
        self.step_inputs_telemetry();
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
        let (k, _, _) = self.current_kinematics();
        for (a, k) in m.asm.iter().zip(&k) {
            let r = k.pose.p - m.r_cg;
            let va = v + q * (om.cross(&r) + k.v);
            let wa = om + k.w;
            e += 0.5 * a.mass * va.norm_squared() + 0.5 * wa.dot(&(a.inertia_at(k) * wa)) + a.mass * g * (cg + q * r).y;
        }
        for (w, wd) in m.wheels.iter().enumerate() {
            e += 0.5 * wd.inertia * self.x[SPIN + w].powi(2);
        }
        e
    }

    /// Why the last step was refused, if it was (the car is frozen until reset).
    pub fn fault(&self) -> Option<Fault> {
        self.fault
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every wheel must be stopped by its coil-over's droop stop well before the linkage
    /// reaches its kinematic limit, where the wheel-height coordinate is singular and the
    /// pose solve has no solution (a car that crossed it integrated to NaN: rolled off a
    /// bridge, a tyre loaded with the car on its side pulled the de Dion to that limit).
    /// Criterion: quasi-static work the stop absorbs between first contact and the limit
    /// exceeds the whole car's kinetic energy at 12 m/s. With the former linear droop
    /// stop it was ~10 kJ per wheel.
    #[test]
    fn droop_stop_absorbs_a_hard_landing_before_the_linkage_limit() {
        let car = Car::new(CarParams::roadster());
        let m = &car.model;
        let x = [0.0; STATE_LEN];
        let mut cache = car.cache;
        let (kins0, ends, ppos, _) = m.kinematics(&x, (0.0, 0.0, 0.0), &mut cache);
        let mass = m.m_s + m.asm.iter().map(|a| a.mass).sum::<f64>();
        let energy = 0.5 * mass * 12.0 * 12.0;
        for (i, sp) in m.springs.iter().enumerate() {
            let def = &m.asm[sp.asm];
            let j = if sp.asm == 2 { i - 2 } else { 0 };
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
                let f = (-m.coilover(sp.front).force(sp.free_length, sp.design_length, len, 0.0)).max(0.0);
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
