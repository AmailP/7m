//! The car description: [`CarParams`] collects every physical parameter of one car. The
//! cars themselves are in [`crate::cars`] (`CarParams::roadster()`).
//!
//! Coordinates: chassis frame, X forward, Y up, Z right, origin on the ground plane at
//! mid-wheelbase on the centreline at design ride height. Corner geometry is given for
//! the right-hand side and mirrored.

pub use crate::axle::{Axle, DeDion, DoubleWishbone, FourLink, LeafAxle, MacPherson, SemiTrailing, StrutFriction, Suspension, SwingAxle, TransverseLeaf, TwinTrailingArm, TwistBeam};
use crate::driveline::{BrakeParams, DriveLayout, DrivelineParams};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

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

#[derive(Clone, Debug)]
pub struct Steering {
    /// Rack displacement at full steering-wheel lock (`steer = ±1`) [m].
    pub rack_travel: f64,
    /// Rack travel per steering-wheel radian [m/rad] (for steering torque). Its sign is
    /// the steering gear's: positive when the rack moves right (+Z) for a right turn of
    /// the steering wheel (steering arms ahead of the axle), negative when it moves left
    /// (arms behind the axle, rack on the bulkhead side).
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

/// Penalty contact of the body against the ground: frame nodes (and the sump, which hangs
/// below them) bearing on the road.
#[derive(Clone, Debug)]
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
#[derive(Clone, Debug)]
pub struct Rim {
    /// Tyre deflection at which the carcass bottoms out and the rim bears [m] (about 85%
    /// of the section height).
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
    /// The lightweight open-wheel roadster (2.0 l engine) with a 75 kg driver.
    pub fn roadster() -> CarParams {
        crate::cars::roadster::params()
    }

    /// The small 1980s three-door hatchback with part-time four-wheel drive, with a 75 kg
    /// driver.
    pub fn hatchback_4x4() -> CarParams {
        crate::cars::hatchback_4x4::params()
    }

    /// The small rear-engined city car of the 1960s, with a 75 kg driver.
    pub fn city_car() -> CarParams {
        crate::cars::city_car::params()
    }

    pub fn cup_hatchback() -> CarParams {
        crate::cars::cup_hatchback::params()
    }

    /// The mid-size rear-drive family saloon of the mid 1970s, with a 75 kg driver.
    pub fn saloon() -> CarParams {
        crate::cars::saloon::params()
    }

    /// The forward-control rear-engined bus of the 1960s, unladen with its driver.
    pub fn bus() -> CarParams {
        crate::cars::bus::params()
    }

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
