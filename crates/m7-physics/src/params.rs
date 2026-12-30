//! The car description: [`CarParams`] collects every physical parameter of one car. The
//! cars themselves are files, `assets/cars/<key>/car.ron`, read by [`crate::car_file`].
//!
//! Coordinates: chassis frame, X forward, Y up, Z right, origin on the ground plane at
//! mid-wheelbase on the centreline at design ride height. Corner geometry is given for
//! the right-hand side and mirrored.

pub use crate::axle::{Axle, DeDion, DoubleWishbone, FourLink, Joint, LeafAxle, MacPherson, PanhardAxle, SemiTrailing, SeparateDamper, SteeredLeafAxle, StrutFriction, Suspension, SwingAxle, TransverseLeaf, TwinTrailingArm, TwistBeam};
use serde::{Deserialize, Serialize};
use crate::driveline::{BrakeParams, DriveLayout, DrivelineParams};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Coil-over spring/damper unit with bump and droop stops.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(default)]
    pub perch_offset: f64,
    /// Where the coil spring sits on an arm rather than at the wheel or joint `rate` is
    /// given for: its lever, spring over wheel. `rate` is the spring's own rate times its
    /// square ([`CoilOver::spring_rate`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lever: Option<f64>,
    /// A spring of rubber, which stiffens as it is loaded. None: a coil, with one rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rubber: Option<Rubber>,
}

/// A rubber spring loaded in compression and shear, shaped to stiffen in proportion to its load:
/// `rate` (the unit's) is its rate under `load`, and under F it is rate x F / load. So the force
/// rises as the exponential of the compression, F = load e^(rate x / load), x from the length
/// under `load`, and the ride frequency is the same whatever the car carries, which is what such
/// springs are shaped for. It pushes a little however far it is let out: the droop stop ends its
/// travel. Without the rubber's own losses, which are the dampers' share.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rubber {
    /// The load the unit's `rate` is given for [N].
    pub load: f64,
}

impl CoilOver {
    /// The spring's rate while it carries `force` [N/m].
    pub fn rate_under(&self, force: f64) -> f64 {
        self.rubber.map_or(self.rate, |r| self.rate * force / r.load)
    }

    /// What the perch has to give for the spring to push with `force` at the length `len`: a
    /// coil's free length, or rubber's length under its `load` [m].
    pub fn length_under(&self, force: f64, len: f64) -> f64 {
        match self.rubber {
            None => len + force / self.rate,
            // (Rubber does not pull: a wheel that carries nothing leaves it next to unloaded.)
            Some(r) => len + r.load / self.rate * (force.max(1.0) / r.load).ln(),
        }
    }

    /// The spring's force at the length `len`, pushing; `free_length` from `length_under` [N].
    pub fn spring_force(&self, free_length: f64, len: f64) -> f64 {
        match self.rubber {
            None => (self.rate * (free_length - len)).max(0.0),
            Some(r) => r.load * (self.rate * (free_length - len) / r.load).exp(),
        }
    }

    /// What the spring holds at the length `len` [J].
    pub fn spring_energy(&self, free_length: f64, len: f64) -> f64 {
        match self.rubber {
            None => 0.5 * self.rate * (free_length - len).max(0.0).powi(2),
            Some(r) => self.spring_force(free_length, len) * r.load / self.rate,
        }
    }

    /// The rate of the coil spring itself [N/m].
    pub fn spring_rate(&self) -> f64 {
        self.lever.map_or(self.rate, |l| self.rate / l.powi(2))
    }

    /// Fit a coil spring of this rate [N/m].
    pub fn set_spring_rate(&mut self, spring: f64) {
        self.rate = self.lever.map_or(spring, |l| spring * l.powi(2));
    }

    /// Force along the unit, positive pushing the ends apart. `free_length` from the perch.
    pub fn force(&self, free_length: f64, design_length: f64, len: f64, len_rate: f64) -> f64 {
        let spring = self.spring_force(free_length, len);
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

    /// The stops alone (bump rubber and droop stop, the coil-over's laws), positive
    /// pushing the ends apart.
    pub fn stops_force(&self, design_length: f64, len: f64) -> f64 {
        let mut f = 0.0;
        let x = (design_length - self.bump_gap) - len;
        if x > 0.0 {
            f += self.bump_rate * x * (1.0 + x / 0.010);
        }
        let x = len - (design_length + self.droop_gap);
        if x > 0.0 {
            f -= self.droop_rate * x * (1.0 + x / 0.010);
        }
        f
    }

    /// Damping alone, positive pushing the ends apart.
    pub fn damping_force(&self, len_rate: f64) -> f64 {
        if len_rate > 0.0 {
            -self.rebound_damping * len_rate
        } else {
            -self.bump_damping * len_rate
        }
    }

    /// The unit's force without its spring (a separate damper with the same damping and
    /// stops), positive pushing the ends apart.
    pub fn damper_force(&self, design_length: f64, len: f64, len_rate: f64) -> f64 {
        let mut f = if len_rate > 0.0 { -self.rebound_damping * len_rate } else { -self.bump_damping * len_rate };
        let x = (design_length - self.bump_gap) - len;
        if x > 0.0 {
            f += self.bump_rate * x * (1.0 + x / 0.010);
        }
        let x = len - (design_length + self.droop_gap);
        if x > 0.0 {
            f -= self.droop_rate * x * (1.0 + x / 0.010);
        }
        f
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Steering {
    /// Rack displacement at full steering-wheel lock (`steer = ±1`) [m]. On an axle with
    /// steering knuckles (`knuckle`) the "rack" here and below is the drop arm's ball, and its
    /// displacement the way along its arc: the arm's length times its swing [rad].
    pub rack_travel: f64,
    /// Rack travel per steering-wheel radian [m/rad] (for steering torque). Its sign is
    /// the steering gear's: positive when the rack moves right (+Z) for a right turn of
    /// the steering wheel (steering arms ahead of the axle), negative when it moves left
    /// (arms behind the axle, rack on the bulkhead side). With a drop arm: its length over the
    /// steering box's ratio.
    pub rack_per_rad: f64,
    /// Driver hands/column lag between commanded and actual rack position [s].
    pub tau: f64,
    /// Power assistance (none: the driver's hands hold all of the torque).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assist: Option<SteeringAssist>,
}

/// Hydraulic power assistance. A valve opened by the driver's own torque (a torsion bar in
/// the steering shaft) lets the pump's pressure help: the help grows with the square of the
/// driver's torque, the usual shape of such a valve near its middle, until the pump's relief
/// pressure, past which the driver holds the rest. It changes the torque in the hands, not
/// where the wheels point: the steering's position is commanded.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteeringAssist {
    /// The most it helps, at the relief pressure [Nm at the steering wheel].
    pub max: f64,
    /// The driver's torque at which it gets there [Nm].
    pub full_at: f64,
}

impl Steering {
    /// The torque in the driver's hands [Nm] when the steering gear asks for `load` [Nm at
    /// the steering wheel].
    pub fn felt_torque(&self, load: f64) -> f64 {
        let Some(a) = &self.assist else { return load };
        let most = a.full_at + a.max;
        let own = if load.abs() >= most {
            load.abs() - a.max
        } else {
            // own + k own^2 = load, k = max / full_at^2
            let k = a.max / (a.full_at * a.full_at);
            2.0 * load.abs() / (1.0 + (1.0 + 4.0 * k * load.abs()).sqrt())
        };
        own.copysign(load)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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

/// Penalty contact of the body against the ground: frame nodes (and the sump, which hangs
/// below them) bearing on the road.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyContact {
    /// Contact points: symmetric frame node pairs (base name, without side suffix) and a
    /// vertical offset [m] (e.g. a sump hanging below the bottom rails).
    pub points: Vec<(String, f64)>,
    /// Points on the outer skin where it stands out past the frame (wing corners, the
    /// front panel, the rear quarters, a bumper's corners): a frame node pair
    /// (base name) carrying the point, and the point's offset from its right-hand node
    /// [m], chassis axes (mirrored for the left). With `points`, at most 24 pairs.
    pub skin: Vec<(String, [f64; 3])>,
    /// Stiffness [N/m] and damping [N s/m] per point (local crush of a steel tube / sump
    /// on asphalt), sliding friction and its regularisation speed [m/s].
    pub k: f64,
    pub c: f64,
    pub mu: f64,
    pub v0: f64,
    /// Largest normal force one point passes into the frame [N]: the crush strength of a
    /// frame node bearing on the ground. A harder hit going into the ground crushes the
    /// node, a permanent set (`Car::under_set`) that is not given back.
    pub max: f64,
}

/// The body structure: its frame definition plus the named nodes the car is attached to
/// that are not part of a suspension, final drive or engine mount.
#[derive(Clone, Debug)]
pub struct Body {
    pub frame: FrameDef,
    /// Frame twist is reported between the axle planes through these symmetric node pairs
    /// (base names; front, rear).
    pub twist_nodes: [String; 2],
    pub contact: BodyContact,
}

/// The rim bearing on the ground once the tyre carcass has bottomed out.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    /// Tyre deflection at which the carcass bottoms out and the rim bears [m] (about 85%
    /// of the section height). The game's crash model reads it too: a crushed wheel corner lets
    /// go over this length, 68 mm at least.
    pub bottoming: f64,
    /// Contact stiffness [N/m] and damping [N s/m] of the rim on the ground (a steel rim
    /// flange crushing on asphalt), and its sliding friction.
    pub k: f64,
    pub c: f64,
    pub mu: f64,
    /// Largest force the rim passes to the suspension [N]: a harder hit bends the
    /// suspension (wishbones, upright, axle tube), a permanent set (`Car::collapse`) that
    /// is not given back.
    pub max: f64,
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
    pub body: Body,
    pub frame_params: FrameParams,
    pub wheelbase: f64,
    pub track_front: f64,
    pub track_rear: f64,
    pub front: Axle,
    pub rear: Axle,
    /// Spring/damper units of each axle (rates and stops; the suspension kind says where
    /// they act).
    pub front_coilover: CoilOver,
    pub rear_coilover: CoilOver,
    /// Anti-roll bars, as force per metre of left/right wheel travel difference [N/m]
    /// (used on axles whose suspension kind has a bar).
    pub front_arb: f64,
    pub rear_arb: f64,
    /// The key of the tyre set fitted (`car_file::TyreSet`): what is on, whatever a player has
    /// changed of its figures.
    pub tyres: String,
    pub tyre_front: TyreParams,
    pub tyre_rear: TyreParams,
    pub rim: Rim,
    pub engine: EngineParams,
    pub drive: DriveLayout,
    pub driveline: DrivelineParams,
    pub brakes: BrakeParams,
    pub aero: Aero,
    pub steering: Steering,
    /// Static cross weight (FL+RR)/total set by the spring perches.
    pub cross_weight: f64,
    /// Gear selected at start / after reset (−1 R, 0 N, 1.. forward).
    pub start_gear: i32,
    /// Settling time used by `Car::new` [s].
    pub settle_time: f64,
}

impl CarParams {
    pub fn axle(&self, axle: usize) -> &Axle {
        if axle == 0 {
            &self.front
        } else {
            &self.rear
        }
    }

    pub fn coilover(&self, axle: usize) -> &CoilOver {
        if axle == 0 {
            &self.front_coilover
        } else {
            &self.rear_coilover
        }
    }

    pub fn arb(&self, axle: usize) -> f64 {
        if axle == 0 {
            self.front_arb
        } else {
            self.rear_arb
        }
    }

    pub fn tyre(&self, axle: usize) -> &TyreParams {
        if axle == 0 {
            &self.tyre_front
        } else {
            &self.tyre_rear
        }
    }
}
