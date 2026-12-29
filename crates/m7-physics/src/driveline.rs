//! Driveline: sequential gearbox with shift timing, clutch (auto or pedal), differentials
//! (open, clutch-type LSD or torque-sensing), an optional part-time transfer or centre
//! differential, brakes, and the rotational dynamics of engine + 4 wheels.
//!
//! Clutch, LSD, transfer and brakes are saturated constraint torques: each computes the
//! torque that would bring its relative speed to zero over `constraint_tau` from the linear
//! rotational equations, clamped to its current capacity (the rigid transfer has none). The
//! coupled set is solved by projected Gauss–Seidel with a fixed number of sweeps
//! (deterministic, continuous in the state).
//!
//! The layout ([`DriveLayout`]) says which axle the gearbox drives, the differential of
//! each driven axle and where its reaction torque goes (the body for a chassis-mounted
//! final drive, the axle for a live axle), and what drives the other axle, if anything: a
//! lever-selected transfer that couples it rigidly to the driven one, or a centre
//! differential that shares the torque between the two all the time.

use serde::{Deserialize, Serialize};
use crate::engine::RPM_TO_RADS;
use nalgebra::Vector3;

/// An axle index (0 front, 1 rear) as a file has it: `Front` or `Rear`.
pub(crate) mod axle_name {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    enum Name {
        Front,
        Rear,
    }

    pub fn serialize<S: Serializer>(axle: &usize, s: S) -> Result<S::Ok, S::Error> {
        if *axle == 0 { Name::Front } else { Name::Rear }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
        Ok(match Name::deserialize(d)? {
            Name::Front => 0,
            Name::Rear => 1,
        })
    }
}

/// Differential of a driven axle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DiffKind {
    /// Equal torque to both wheels whatever their speeds.
    #[default]
    Open,
    /// Clutch-type limited slip: locking torque up to preload + ramp × input torque, plus
    /// an optional viscous coupling (the driveline's `lsd_*` settings).
    ClutchLsd,
    /// Torque-sensing (crossed worm gears): the gears' friction grows with the torque they
    /// carry, so one wheel can get up to `bias` times the other's torque, and with one
    /// wheel unloaded the other gets nothing either. No preload.
    TorqueSensing {
        /// Largest torque of one wheel over the other's while the engine drives forwards.
        bias: f64,
        /// The same for a torque of the other sense (the engine's braking, driving in
        /// reverse): the gears' thrust then rests on the other end's washers.
        bias_coast: f64,
    },
}

impl DiffKind {
    /// Friction torque of a torque-sensing differential per unit of its input torque, as a
    /// torque taken from one wheel and given to the other: with T/2 (1 ± (B − 1)/(B + 1)) at
    /// the wheels their ratio is B. `input`'s sign says which bias holds.
    fn bias_share(bias: f64, bias_coast: f64, input: f64) -> f64 {
        let b = if input >= 0.0 { bias } else { bias_coast };
        0.5 * (b - 1.0) / (b + 1.0)
    }

    /// Why its figures cannot be, if they cannot.
    pub fn fault(&self) -> Option<&'static str> {
        match self {
            DiffKind::TorqueSensing { bias, bias_coast } if !(*bias >= 1.0 && *bias_coast >= 1.0) => {
                Some("bias and bias_coast are at least 1")
            }
            _ => None,
        }
    }
}

/// Where a final drive's housing reacts its torque.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DiffMount {
    /// Housing bolted to the body: the reaction is spread over these frame nodes (full
    /// names, at least three, not collinear).
    Body(Vec<String>),
    /// Housing in a live axle: the reaction acts on the axle's unsprung assembly.
    Axle,
}

/// Final drive of one axle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalDrive {
    pub diff: DiffKind,
    pub mount: DiffMount,
}

/// Lever-selected part-time transfer: couples the other axle's final drive rigidly to the
/// gearbox output (no centre differential). With a low range the lever has a third place
/// ([`TransferPlace`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub drive: FinalDrive,
    /// Final-drive ratio of the coupled axle over that of the driven axle (overall, with
    /// any transfer gearing): the coupled carrier turns at 1/ratio of the driven one.
    pub ratio: f64,
    /// The coupled final drive's own ratio: input (propeller) shaft speed over its
    /// carrier speed. The propeller shaft carries the coupled carrier's torque divided by
    /// it; the transfer gearing between the gearbox output and the propeller shaft
    /// follows from it and `ratio`.
    pub final_drive: f64,
    /// Axis of the shaft into the coupled final drive (chassis axes, e.g. a propshaft
    /// along X).
    pub input_axis: Vector3<f64>,
    /// Rotating inertia of the propeller shaft and the coupled final drive (pinion, crown
    /// wheel, carrier), referred to the coupled carrier [kg m²]. Lumped half on each of
    /// the axle's wheels: exact for the two wheels turning together, too much by that
    /// share when they turn at different speeds.
    pub shaft_inertia: f64,
    /// Free-wheeling hubs: with the lever out the wheels are disconnected from the
    /// coupled final drive. Without them (false) the wheels keep turning the final drive
    /// and the propeller shaft (their inertia and spin loss act with the lever out too).
    pub freewheel_hubs: bool,
    /// Lever position when the car is built.
    pub engaged: bool,
    /// The low range, if the transfer case has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_range: Option<LowRange>,
}

/// Reduction gears between the gearbox and both final drives, in use in
/// [`TransferPlace::Low4`]. They are in the engine unit, which reacts their torque.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LowRange {
    /// Speed in over speed out.
    pub ratio: f64,
    /// Mesh efficiency of the reduction, on top of the gearbox's and the final drive's.
    pub efficiency: f64,
}

/// Where the transfer's lever is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferPlace {
    /// The driven axle alone.
    #[default]
    High2,
    /// Both axles, coupled rigidly.
    High4,
    /// Both axles, coupled rigidly, through the low range.
    Low4,
}

/// Full-time drive to the other axle through an epicyclic centre differential, behind the
/// gearbox's final drive: the gears fix how the input torque is shared, whatever the two
/// axles' speeds, and the input turns at the mean of the two weighted by the shares. Both
/// axles have the same overall ratio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CentreDiff {
    /// The other axle's final drive.
    pub drive: FinalDrive,
    /// Share of the input torque that goes to the axle the gearbox sits at
    /// ([`DriveLayout::driven_axle`]); the rest goes to the other.
    pub driven_share: f64,
    /// The other final drive's own ratio: propeller-shaft speed over its carrier speed.
    pub final_drive: f64,
    /// Axis of the propeller shaft (chassis axes).
    pub input_axis: Vector3<f64>,
    /// Rotating inertia of the propeller shaft and the other final drive, referred to its
    /// carrier [kg m²]; lumped as [`Transfer::shaft_inertia`].
    pub shaft_inertia: f64,
    /// Viscous coupling between the differential's two outputs, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viscous: Option<ViscousCoupling>,
}

impl CentreDiff {
    /// Why its figures cannot be, if they cannot.
    pub fn fault(&self) -> Option<&'static str> {
        if !(self.driven_share > 0.0 && self.driven_share < 1.0) {
            return Some("driven_share is between 0 and 1");
        }
        if !(self.final_drive > 0.0 && self.shaft_inertia >= 0.0) {
            return Some("final_drive is above 0, shaft_inertia is not below");
        }
        let bad = |v: &ViscousCoupling| {
            !(v.torque >= 0.0 && v.at_rpm > 0.0 && v.exponent > 0.0 && v.exponent <= 1.0 && v.newtonian_rpm > 0.0)
        };
        if self.viscous.as_ref().is_some_and(bad) {
            return Some("viscous: torque is not below 0, at_rpm and newtonian_rpm above it, exponent above 0 and at most 1");
        }
        self.drive.diff.fault()
    }
}

/// Torque of a viscous coupling over the speed difference of its two sides: plates in
/// silicone oil. The oil is sheared straight in proportion to the speed at small
/// differences and thins above them, where the torque follows a power law:
/// T(d) = `torque` f(d) / f(`at_rpm`), f(d) = d / (1 + (d / `newtonian_rpm`)²)^((1 − `exponent`) / 2).
/// The oil's temperature is not followed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViscousCoupling {
    /// Torque [Nm] at a speed difference of `at_rpm`.
    pub torque: f64,
    pub at_rpm: f64,
    /// Power of the speed difference the torque grows with (1: an oil that does not thin).
    pub exponent: f64,
    /// Speed difference where the oil begins to thin [rpm].
    pub newtonian_rpm: f64,
}

impl ViscousCoupling {
    /// Torque [Nm] for a speed difference [rad/s], of the same sign.
    pub fn torque(&self, difference: f64) -> f64 {
        let w0 = self.newtonian_rpm * RPM_TO_RADS;
        let f = |d: f64| d / (1.0 + (d / w0) * (d / w0)).powf(0.5 * (1.0 - self.exponent));
        self.torque * f(difference) / f(self.at_rpm * RPM_TO_RADS)
    }
}

/// Which wheels the engine drives and where the drive torques react.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriveLayout {
    /// Unit vector of positive crank rotation (chassis axes): the engine unit reacts the
    /// engine torque about it. The gearbox output and the driven axle's input shaft are
    /// parallel to it.
    pub crank_axis: Vector3<f64>,
    /// Frame nodes (full names) that carry the engine unit's reaction torque.
    pub engine_mounts: Vec<String>,
    /// Axle the gearbox drives: 0 front, 1 rear.
    #[serde(with = "axle_name")]
    pub driven_axle: usize,
    pub drive: FinalDrive,
    /// Optional part-time drive to the other axle.
    pub transfer: Option<Transfer>,
    /// Optional full-time drive to the other axle (a car has this or a transfer, not both).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centre: Option<CentreDiff>,
}

impl DriveLayout {
    /// Why its differentials cannot be, if they cannot, with a gearbox without synchromesh
    /// (`crash_box`) or with one.
    pub fn fault(&self, crash_box: bool) -> Option<String> {
        let say = |place: &str, why: &str| Some(format!("{place}: {why}"));
        if let Some(why) = self.drive.diff.fault() {
            return say("drive", why);
        }
        if let Some(why) = self.transfer.as_ref().and_then(|t| t.drive.diff.fault()) {
            return say("transfer", why);
        }
        let centre = self.centre.as_ref()?;
        if self.transfer.is_some() {
            return say("centre", "a car has a centre differential or a transfer, not both");
        }
        if crash_box {
            return say("centre", "not worked out for a gearbox without synchromesh (crash_box)");
        }
        centre.fault().and_then(|why| say("centre", why))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrivelineParams {
    /// Forward ratios, 1st gear first (the number of forward gears is its length).
    pub ratios: Vec<f64>,
    pub reverse: f64,
    pub final_drive: f64,
    /// Mesh efficiency (gearbox × final drive) in indirect gears and in the direct gear.
    pub efficiency_indirect: f64,
    pub efficiency_direct: f64,
    /// The direct-drive gear (input shaft locked to output), if any.
    pub direct_gear: Option<i32>,
    /// Spin (churning/bearing) loss at the differential carrier [Nm per rad/s].
    pub spin_loss: f64,
    /// Clutch torque capacity [Nm].
    pub clutch_capacity: f64,
    /// Automatic clutch (pedal still overrides).
    pub auto_clutch: bool,
    /// Auto-clutch launch: capacity rises as ((rpm − bite)/(full − bite))².
    pub launch_bite_rpm: f64,
    pub launch_full_rpm: f64,
    /// Auto-clutch drive engagement on gearbox input speed (anti-stall below `lo`). It only
    /// applies once the clutch has synchronised (see [`Gearbox::clutch_locked`]).
    pub drive_lo_rpm: f64,
    pub drive_hi_rpm: f64,
    /// Engine-over-input slip below which the auto clutch counts as synchronised [rpm].
    pub sync_rpm: f64,
    /// Before synchronisation the drive engagement is taken up as (1 − slip/this)²: the
    /// clutch closes as the slip falls instead of being dumped at high slip [rpm].
    pub takeup_slip_rpm: f64,
    /// LSD preload [Nm] and ramp (locking torque per unit input torque).
    pub lsd_preload: f64,
    pub lsd_ramp: f64,
    /// Locking per unit input torque on the overrun (engine braking) side of the ramps.
    pub lsd_ramp_coast: f64,
    /// Viscous coupling across the differential (viscous LSD): transfer torque per unit
    /// wheel speed difference [Nm per rad/s], saturating at `lsd_viscous_max` [Nm]
    /// (T = max · tanh(c Δω / max)). 0 = none.
    pub lsd_viscous: f64,
    pub lsd_viscous_max: f64,
    /// Time constant used by saturated constraint torques [s].
    pub constraint_tau: f64,
    /// Upshift: torque cut / neutral time; downshift neutral (blip) time; re-engagement ramp.
    pub upshift_cut: f64,
    pub downshift_neutral: f64,
    pub engage_time: f64,
    pub auto_blip: bool,
    /// Upshift with the automatic clutch, as a driver lifting through an H-pattern change
    /// (or a robotised manual): fuel stays cut after the gear is selected until the clutch
    /// has pulled the engine down to the new gear's input speed (within `sync_rpm`), for at
    /// most this long [s]. 0 = flat shift (fuel back as soon as the gear is in).
    pub upshift_sync_cut: f64,
    /// Wheel spin inertias (wheel, tyre, hub, disc; rear includes half-shaft) [kg m²].
    pub wheel_inertia_front: f64,
    pub wheel_inertia_rear: f64,
    /// A gearbox without synchromesh (dog engagement, "crash" box), or None: every gear
    /// synchronised (the time-based change above, the synchro taken as ideal).
    pub crash_box: Option<CrashBox>,
}

/// A gearbox without synchromesh: each gear is engaged by a sliding dog sleeve, with
/// nothing that brings the two sides to the same speed first. The gearbox input side (input
/// shaft, clutch disc, layshaft cluster and the free-running gears) is a body of its own
/// while no gear is engaged (`Gearbox::input_omega`, stepped outside the RK4 stages like
/// the rest of the gearbox state): the clutch couples it to the engine, drag slows it.
///
/// A gear engages only when the dogs' relative speed is below [`CrashBox::tolerance`]
/// (the dogs must pass into the gaps during the sleeve's axial travel). Above it the dog
/// tips clash ("grind"). Real grinding is a train of tooth-tip impacts, `dogs` per
/// relative revolution, each rejecting the sleeve; that is not modelled. Its mean effect
/// stands in as a PLACEHOLDER, kept small: a friction torque `dog_mu × fork_force ×
/// dog_radius` at the dogs between the input side and the output, for as long as the lever
/// is pushed (with the clutch open it pulls the light input side towards the output's
/// speed, with the clutch closed it drags the engine too). The impact rate (dogs times
/// the relative speed over 2π) is reported as the grind intensity, for sound. An
/// unassisted push lasts `push_time`; if the dogs have not matched by then, the lever comes
/// back to neutral (`ShiftPhase::NeutralHeld`).
///
/// With `assist`, the box is shifted as a competent driver does it (double declutching):
/// clutch out, lever to neutral, clutch in and match the engine to the new gear's input
/// speed (closed throttle on an upshift, a blip on a downshift; with the engine at idle
/// above the target, release and let the input coast down), clutch out, push only when the
/// speeds match within half the tolerance, then clutch back in. Slower than a synchromesh
/// box. As a driver would, it refuses (and reports, [`ShiftRefusal`]) a change whose
/// input speed is beyond the engine's limit or of the wrong sense (reverse while rolling
/// forwards, a forward gear while rolling backwards), and gives up a change that has not
/// completed within `change_timeout` (lever to neutral, clutch released). For reverse it
/// waits `DrivelineParams::reverse_push` before it refuses. A new lever input cancels a change in
/// progress, but for reverse asked for again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrashBox {
    /// Rotating inertia of the input side referred to the input shaft [kg m²].
    pub input_inertia: f64,
    /// Drag on the input side (bearings, oil churning): constant [Nm] and per rad/s.
    pub input_drag: [f64; 2],
    /// Number of dogs on a sleeve (impacts per relative revolution while grinding).
    pub dogs: f64,
    /// Free angle of each gap the mating dogs enter through [deg] and the sleeve's axial
    /// travel time into mesh [s]. Tolerance on the dogs' relative speed: gap / travel time.
    pub dog_gap_deg: f64,
    pub dog_travel_time: f64,
    /// Dog-face friction while clashing: coefficient, the sleeve's mean dog radius [m] and
    /// the axial force of the driver's push at the sleeve [N].
    pub dog_mu: f64,
    pub dog_radius: f64,
    pub fork_force: f64,
    /// How long one push on the lever lasts before the driver gives up [s].
    pub push_time: f64,
    /// Shift as a competent driver would (double declutch, rev-match), see above.
    pub assist: bool,
    /// Time to move the clutch pedal fully in or out (assisted shift) [s].
    pub pedal_time: f64,
    /// Assisted change given up after this long [s].
    pub change_timeout: f64,
}

/// How fast the gearbox's output shaft turns forwards [rad/s], and how fast it would if the driven wheels rolled with the car.
#[derive(Clone, Copy, Debug, Default)]
pub struct Forward {
    pub shaft: f64,
    pub rolling: f64,
}

/// Why a gearbox refused a change, or the shift assist of one without synchromesh gave it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShiftRefusal {
    #[default]
    None,
    /// The new gear's input speed would be beyond the engine's limit.
    OverRev,
    /// The shift assist: a forward gear while rolling backwards.
    WrongDirection,
    /// The change did not complete in time.
    Timeout,
    /// Reverse while the car rolls forwards (every gearbox, `DrivelineParams::reverse_meshes`).
    RollingForward,
    /// Reverse while the car stands and its driven wheels still turn forwards.
    WheelsTurning,
}

impl ShiftRefusal {
    /// Code for telemetry: 0 none, 1 over-rev, 2 wrong direction, 3 timeout, 4 reverse while rolling forwards,
    /// 5 reverse while the wheels turn.
    pub fn code(self) -> i32 {
        match self {
            ShiftRefusal::None => 0,
            ShiftRefusal::OverRev => 1,
            ShiftRefusal::WrongDirection => 2,
            ShiftRefusal::Timeout => 3,
            ShiftRefusal::RollingForward => 4,
            ShiftRefusal::WheelsTurning => 5,
        }
    }
}

impl CrashBox {
    /// Largest relative speed of the dogs at which they engage [rad/s].
    pub fn tolerance(&self) -> f64 {
        self.dog_gap_deg.to_radians() / self.dog_travel_time
    }

    /// Friction torque at the dogs while they clash [Nm].
    pub fn grind_torque(&self) -> f64 {
        self.dog_mu * self.fork_force * self.dog_radius
    }
}

impl DrivelineParams {
    /// The fastest the output shaft may turn forwards for reverse to go in [rad/s]: its gears are pushed into each other by their teeth,
    /// with no synchromesh (assumed for every car). A tooth must find its gap while the wheel is pushed in, so the limit is the gap
    /// over the time of the push, as `CrashBox::tolerance` has it for the dogs, whose own figure it is where a car has them. Else the gap
    /// is half a pitch of `REVERSE_TEETH`, the input shaft standing with the clutch down: 2.9 rad/s, 0.5 to 1.1 km/h in the high range.
    pub fn reverse_tolerance(&self) -> f64 {
        /// Teeth of reverse's wheel on the output shaft: the mean of the four that the homologation forms of our cars give, 52, 47, 42 and
        /// 36. Taken for every car.
        const REVERSE_TEETH: f64 = 44.0;
        /// How long the wheel takes to go in [s]: assumed, la Piera's dogs' (an estimate too).
        const TRAVEL_TIME: f64 = 0.025;
        self.crash_box.as_ref().map_or(std::f64::consts::PI / REVERSE_TEETH / TRAVEL_TIME, CrashBox::tolerance)
    }

    /// Whether reverse goes in. The car's own speed counts beside the shaft's: locked wheels stop the shaft and not the car.
    pub fn reverse_meshes(&self, forward: Forward) -> bool {
        forward.shaft.max(forward.rolling) <= self.reverse_tolerance()
    }

    /// How long the hand pushes the lever towards reverse before it gives up [s]: a press just before the car stands is not lost. An
    /// estimate, la Piera's push by hand, whose own figure it is where a car has one.
    pub fn reverse_push(&self) -> f64 {
        self.crash_box.as_ref().map_or(0.4, |cb| cb.push_time)
    }

    /// Whether every gear has synchromesh (no [`CrashBox`]).
    pub fn synchromesh(&self) -> bool {
        self.crash_box.is_none()
    }

    /// Number of forward gears.
    pub fn top_gear(&self) -> i32 {
        self.ratios.len() as i32
    }

    /// Overall ratio (engine / driven carrier speed) for a gear (-1 reverse, 0 neutral).
    pub fn overall_ratio(&self, gear: i32) -> Option<f64> {
        match gear {
            -1 => Some(-self.reverse * self.final_drive),
            g if g >= 1 && g <= self.top_gear() => Some(self.ratios[(gear - 1) as usize] * self.final_drive),
            _ => None,
        }
    }

    pub fn gearbox_ratio(&self, gear: i32) -> f64 {
        match gear {
            -1 => -self.reverse,
            g if g >= 1 && g <= self.top_gear() => self.ratios[(gear - 1) as usize],
            _ => 0.0,
        }
    }

    pub fn efficiency(&self, gear: i32) -> f64 {
        if Some(gear) == self.direct_gear {
            self.efficiency_direct
        } else {
            self.efficiency_indirect
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrakeParams {
    /// Maximum brake torque per front / rear wheel at full pedal [Nm]; the rear's without `rear_valve`.
    pub front_max: f64,
    pub rear_max: f64,
    /// The valve in the rear brake line, where the car has one whose law is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rear_valve: Option<RearValve>,
    /// Handbrake torque per wheel of `handbrake_axle` at full lever [Nm].
    pub handbrake_max: f64,
    /// Axle the handbrake acts on: 0 front, 1 rear.
    #[serde(with = "axle_name")]
    pub handbrake_axle: usize,
}

/// A hand lever and two cables working leading-trailing drum brakes: the hardware behind
/// `handbrake_max` on the cars whose handbrake works in the rear drums. No drawing or
/// measurement of any one car's linkage was found, so the three linkage figures are
/// estimates of what such linkages usually are, the same for every car; each car puts in
/// its own drum radius and shoe factor (and the race-trim cup hatchback a hand lever of
/// its own, an assumed part). A maker sizes the linkage to the car, so the
/// lighter cars probably get more here than they had. Not modelled: cable stretch,
/// linings that fade, a linkage out of adjustment.
pub mod handbrake_hw {
    /// Pull at the grip at full lever [N] (assumed: a hard pull with one arm). The
    /// figure is the most the type-approval rules for cars let a hand-operated parking
    /// brake need to hold the laden car on their test slope (400 N); a driver can pull
    /// harder than that.
    pub const HAND_FORCE: f64 = 400.0;
    /// Lever ratio, grip to cable pin (estimate: a grip about 300 mm from the pivot, the
    /// pin about 43 mm; floor levers are about 6 to 8).
    pub const LEVER_RATIO: f64 = 7.0;
    /// Share of the pull that reaches the drums through the equaliser, cables and guides
    /// (estimate: sheathed cables lose about 20 to 40 %).
    pub const CABLE_EFFICIENCY: f64 = 0.7;
    /// Force on each shoe, referred to the shoe's tip where the wheel cylinder pushes,
    /// over the force in that drum's cable (estimate). The lever in the drum, about 5
    /// to 1, pushes the leading shoe through a strut just below the wheel cylinder (at
    /// about 0.8 of the cylinder's arm about the shoe's abutment: 5 x 0.8 = 4.0) and
    /// its own shoe at its pivot near the tip with one cable force less (4 x 0.95 =
    /// 3.8): the mean of the two.
    pub const SHOE_LEVER: f64 = 3.9;

    /// Force on each shoe of each drum at full lever, referred to the shoe's tip [N]:
    /// the cable pull, halved by the equaliser, through the lever in the drum (3822 N).
    pub fn shoe_force() -> f64 {
        shoe_force_with(LEVER_RATIO)
    }
    /// The same with a hand lever of another ratio (a car that fits its own lever).
    pub fn shoe_force_with(lever_ratio: f64) -> f64 {
        HAND_FORCE * lever_ratio * CABLE_EFFICIENCY / 2.0 * SHOE_LEVER
    }
    /// Handbrake torque per wheel at full lever [Nm]: shoe factor x shoe force x drum
    /// radius, as the foot brake's with the wheel cylinder's force (`shoe_factor`: drum
    /// torque over one shoe's actuating force times the drum radius).
    pub fn drum_torque(shoe_factor: f64, drum_radius: f64) -> f64 {
        drum_torque_with(LEVER_RATIO, shoe_factor, drum_radius)
    }
    /// The same with a hand lever of another ratio.
    pub fn drum_torque_with(lever_ratio: f64, shoe_factor: f64, drum_radius: f64) -> f64 {
        shoe_factor * shoe_force_with(lever_ratio) * drum_radius
    }
}

/// A pressure-reducing valve in the rear brake line: the line's whole pressure up to the cut-in, `share` of what it rises beyond it. Where
/// the part's lever follows the rear axle, the cut-in goes with the gap between axle and body, which is how such a part feels the load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RearValve {
    /// Line pressure at full pedal [Pa]: that of `rear_max` and `front_max`.
    pub line: f64,
    /// Pressure at which the valve cuts in, the rear wheels at their design height [Pa].
    pub cut_in: f64,
    /// What it lets on of the rise beyond the cut-in: 0 (a limiter) to 1 (no valve).
    pub share: f64,
    /// How the cut-in rises with the rear wheels' mean travel into bump [Pa/m]; 0 for a fixed one.
    #[serde(default, skip_serializing_if = "crate::car_file::is_zero")]
    pub cut_in_per_travel: f64,
}

impl RearValve {
    /// The part of the full line pressure that reaches the rear brakes, at pedal `brake` (0 to 1) and the rear wheels' mean `travel` [m].
    pub fn passed(&self, brake: f64, travel: f64) -> f64 {
        let cut_in = (self.cut_in + self.cut_in_per_travel * travel).max(0.0) / self.line;
        brake.min(cut_in + self.share * (brake - cut_in))
    }
}

impl BrakeParams {
    /// Pedal torque on a rear wheel [Nm], at pedal `brake` (0 to 1) and the rear wheels' mean `travel` [m].
    pub fn rear_torque(&self, brake: f64, travel: f64) -> f64 {
        self.rear_valve.as_ref().map_or(brake, |v| v.passed(brake, travel)) * self.rear_max
    }

    pub fn front_bias(&self) -> f64 {
        self.front_max / (self.front_max + self.rear_max)
    }
}

/// Shift phases of the sequential gearbox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShiftPhase {
    Engaged,
    /// Gearbox in neutral while changing; `up` selects torque cut vs blip. `left` below zero: the lever is pushed towards reverse, which
    /// waits for the car to slow down (`DrivelineParams::reverse_push`).
    Neutral { left: f64, up: bool },
    /// Clutch ramping back in over `total`.
    Engaging { t: f64, total: f64 },
    /// A gearbox without synchromesh ([`CrashBox`]): a change from gear `from` to the
    /// target in progress, at `stage` for `t` seconds, `total` seconds since it began.
    Dog { stage: DogStage, t: f64, total: f64, up: bool, from: i32, assist: bool },
    /// Without synchromesh: the lever held in neutral (put there by the driver, or come
    /// back after a refused push or a change given up). The next change starts from `from`
    /// (the gear it came from).
    NeutralHeld { from: i32 },
}

/// Stages of a change on a gearbox without synchromesh (see [`CrashBox`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DogStage {
    /// Assisted: clutch pedal going in (still in the old gear), then the lever to neutral.
    Declutch,
    /// Assisted, in neutral: clutch coming out (closed), engine and input shaft brought to
    /// the new gear's input speed (closed throttle up, blip down).
    Match,
    /// Assisted, in neutral: clutch pedal going in again.
    Release,
    /// Assisted, in neutral, clutch open: waiting for the input to coast to the target.
    Wait,
    /// The lever pushed towards the target gear: engages when the dogs match, grinds
    /// while they do not.
    Push,
}

/// What a step of a gearbox without synchromesh did to the rotating parts outside the
/// gearbox (applied by the car to its state): the engine's new speed and the change of the
/// driven final drive's carrier speed (both driven wheels) from dog engagement and grinding.
#[derive(Clone, Copy, Debug, Default)]
pub struct DogStep {
    pub engine_omega: f64,
    pub carrier_delta: f64,
}

/// Sequential gearbox state (updated once per step, outside the RK4 stages).
#[derive(Clone, Copy, Debug)]
pub struct Gearbox {
    pub gear: i32,
    pub target: i32,
    pub phase: ShiftPhase,
    /// Auto clutch closed and holding (latched at synchronisation, released when the
    /// gearbox input drops below the drive band, neutral is selected or the pedal is used).
    /// While open, only the launch (engine-speed) capacity acts, so the clutch takes up
    /// drive progressively instead of being dumped at high slip.
    pub clutch_locked: bool,
    /// Time left of the post-upshift fuel cut that lasts until the clutch synchronises [s].
    pub sync_cut: f64,
    /// Without synchromesh: speed of the gearbox input shaft [rad/s] (in gear, the driven
    /// carrier's times the overall ratio; in neutral, its own state).
    pub input_omega: f64,
    /// Without synchromesh: relative speed of clashing dogs [rad/s] and the grind torque at
    /// the dogs [Nm] during the last step (0 when not grinding).
    pub grind_speed: f64,
    pub grind_torque: f64,
    /// Without synchromesh: assisted upshift holding the fuel off this step (engine above
    /// the new gear's input speed).
    pub assist_cut: bool,
    /// Without synchromesh: clutch engagement of an assisted change while still in the old
    /// gear (its pedal going in).
    pub dog_clutch: f64,
    /// Without synchromesh: dog engagements so far.
    pub engagements: u32,
    /// Changes refused so far.
    pub refusals: u32,
    /// Without synchromesh: grind intensity, dog-tip impacts per second during the last
    /// step (0 when not grinding).
    pub grind_rate: f64,
    /// The last refusal (cleared by the next change).
    pub refusal: ShiftRefusal,
}

impl Gearbox {
    pub fn new(gear: i32) -> Gearbox {
        Gearbox {
            gear,
            target: gear,
            phase: ShiftPhase::Engaged,
            clutch_locked: false,
            sync_cut: 0.0,
            input_omega: 0.0,
            grind_speed: 0.0,
            grind_torque: 0.0,
            assist_cut: false,
            dog_clutch: 1.0,
            engagements: 0,
            refusals: 0,
            grind_rate: 0.0,
            refusal: ShiftRefusal::None,
        }
    }

    pub fn shift(&mut self, p: &DrivelineParams, up: bool) {
        if let Some(cb) = &p.crash_box {
            self.shift_crash(p, cb, up);
            return;
        }
        let base = self.target;
        let next = if up { (base + 1).min(p.top_gear()) } else { (base - 1).max(-1) };
        if next == base {
            // (Reverse asked for again while the lever is pushed towards it: a new push.)
            if let ShiftPhase::Neutral { left, up: false } = &mut self.phase {
                *left = left.max(0.0);
            }
            return;
        }
        self.target = next;
        self.refusal = ShiftRefusal::None;
        self.sync_cut = if up && next > 1 { p.upshift_sync_cut } else { 0.0 };
        let left = if up { p.upshift_cut } else { p.downshift_neutral };
        self.phase = ShiftPhase::Neutral { left, up };
        self.gear = 0;
    }

    /// Straight to neutral from any gear, or from the middle of a change (no cut, no blip).
    pub fn neutral(&mut self) {
        self.gear = 0;
        self.target = 0;
        self.phase = ShiftPhase::Engaged;
        self.clutch_locked = false;
        self.sync_cut = 0.0;
    }

    /// Reverse does not go in: the lever stays in neutral, and it is said why.
    fn refuse_reverse(&mut self, p: &DrivelineParams, forward: Forward) {
        self.neutral();
        self.refusal = Self::why_no_reverse(p.reverse_tolerance(), forward);
        self.refusals += 1;
    }

    /// Why reverse did not go in at this `limit` [rad/s]: the car's speed, or its wheels' alone.
    fn why_no_reverse(limit: f64, forward: Forward) -> ShiftRefusal {
        if forward.rolling > limit {
            ShiftRefusal::RollingForward
        } else {
            ShiftRefusal::WheelsTurning
        }
    }

    /// One step of `dt`.
    pub fn update(&mut self, p: &DrivelineParams, dt: f64, forward: Forward) {
        if !matches!(self.phase, ShiftPhase::Neutral { .. }) {
            self.sync_cut = (self.sync_cut - dt).max(0.0);
        }
        match self.phase {
            ShiftPhase::Engaged => {}
            ShiftPhase::Neutral { left, up } => {
                let left = left - dt;
                if left <= 0.0 && self.target == -1 && !p.reverse_meshes(forward) {
                    if left > -p.reverse_push() {
                        self.phase = ShiftPhase::Neutral { left, up };
                    } else {
                        self.refuse_reverse(p, forward);
                    }
                } else if left <= 0.0 {
                    self.gear = self.target;
                    self.phase = if self.gear == 0 {
                        ShiftPhase::Engaged
                    } else {
                        ShiftPhase::Engaging { t: 0.0, total: p.engage_time }
                    };
                } else {
                    self.phase = ShiftPhase::Neutral { left, up };
                }
            }
            ShiftPhase::Engaging { t, total } => {
                let t = t + dt;
                self.phase = if t >= total { ShiftPhase::Engaged } else { ShiftPhase::Engaging { t, total } };
            }
            // A gearbox without synchromesh steps these in `update_crash`.
            ShiftPhase::Dog { .. } | ShiftPhase::NeutralHeld { .. } => {}
        }
    }

    /// Without synchromesh: a change requested by the lever (see [`CrashBox`]). During a
    /// change in progress the lever input cancels it instead: back into the old gear if the
    /// assist had not yet left it, else the lever held in neutral. Reverse asked for again is
    /// pushed for anew.
    fn shift_crash(&mut self, p: &DrivelineParams, cb: &CrashBox, up: bool) {
        if let ShiftPhase::Dog { stage, t, total, .. } = &mut self.phase {
            // (Reverse asked for again while the lever is pushed towards it: a new push, as in the other boxes.)
            if self.target == -1 && !up {
                *total = 0.0;
                if *stage == DogStage::Push {
                    *t = 0.0; // (in the other stages it is the clutch pedal's travel)
                }
                return;
            }
        }
        if let ShiftPhase::Dog { from, .. } = self.phase {
            self.grind_speed = 0.0;
            self.grind_torque = 0.0;
            self.grind_rate = 0.0;
            self.assist_cut = false;
            self.dog_clutch = 1.0;
            if self.gear != 0 {
                self.target = self.gear;
                self.phase = ShiftPhase::Engaged;
            } else {
                self.target = 0;
                self.phase = ShiftPhase::NeutralHeld { from };
            }
            return;
        }
        let base = match self.phase {
            ShiftPhase::NeutralHeld { from } => from,
            _ => self.target,
        };
        let next = if up { (base + 1).min(p.top_gear()) } else { (base - 1).max(-1) };
        if next == base {
            return;
        }
        if next == 0 {
            // Out of gear into neutral: nothing to match.
            self.neutral();
            return;
        }
        self.target = next;
        self.sync_cut = 0.0;
        self.grind_speed = 0.0;
        self.grind_torque = 0.0;
        self.grind_rate = 0.0;
        self.assist_cut = false;
        self.refusal = ShiftRefusal::None;
        self.dog_clutch = 1.0;
        let stage = if cb.assist { DogStage::Declutch } else { DogStage::Push };
        if !cb.assist {
            // The lever leaves the old gear at once and is pushed towards the new one.
            self.gear = 0;
        }
        self.phase = ShiftPhase::Dog { stage, t: 0.0, total: 0.0, up, from: base, assist: cb.assist };
    }

    /// The lever to neutral and held there. Without synchromesh it remembers the gear it
    /// came from (the next change starts from there; a push from neutral is the driver's
    /// own double declutch or clutchless change); with synchromesh, plain neutral.
    pub fn lever_neutral(&mut self, p: &DrivelineParams) {
        if p.crash_box.is_none() {
            self.neutral();
            return;
        }
        let from = match self.phase {
            ShiftPhase::Dog { from, .. } | ShiftPhase::NeutralHeld { from } => from,
            _ => self.gear,
        };
        self.neutral();
        if from != 0 {
            self.phase = ShiftPhase::NeutralHeld { from };
        }
    }

    /// Without synchromesh: clutch engagement in neutral (pedal, or the assisted shift's
    /// own pedal), 0..1.
    fn assist_clutch(cb: &CrashBox, phase: ShiftPhase, pedal: f64) -> f64 {
        match phase {
            ShiftPhase::Dog { assist: true, stage, t, .. } => {
                let f = if cb.pedal_time > 0.0 { (t / cb.pedal_time).clamp(0.0, 1.0) } else { 1.0 };
                match stage {
                    DogStage::Declutch | DogStage::Release => 1.0 - f,
                    DogStage::Match => f,
                    DogStage::Wait | DogStage::Push => 0.0,
                }
            }
            _ => (1.0 - pedal).clamp(0.0, 1.0),
        }
    }

    /// Without synchromesh: one step of the gearbox's own dynamics, after the RK4 step
    /// (see [`CrashBox`]). `engine_omega`/`engine_inertia`: the engine; `carrier` and
    /// `carrier_inertia`: the driven final drive's carrier speed and the spin inertia of
    /// its two wheels; `pedal` the clutch pedal; `idle`/`limit` the engine's idle and
    /// limiter speeds [rad/s]. Returns the engine's new speed and the carrier speed change
    /// (angular momentum exchanged by the clutch, the dogs' grinding and engagement).
    #[allow(clippy::too_many_arguments)]
    pub fn update_crash(
        &mut self,
        p: &DrivelineParams,
        dt: f64,
        engine_omega: f64,
        engine_inertia: f64,
        carrier: f64,
        carrier_inertia: f64,
        pedal: f64,
        idle: f64,
        limit: f64,
        forward: Forward,
    ) -> DogStep {
        let cb = p.crash_box.as_ref().expect("update_crash needs a crash box");
        let mut out = DogStep { engine_omega, carrier_delta: 0.0 };
        self.grind_speed = 0.0;
        self.grind_torque = 0.0;
        self.assist_cut = false;
        let tol = cb.tolerance();
        // (The dogs alone would let reverse in with the driven wheels locked and the car still rolling.)
        let wrong_way = self.target == -1 && !p.reverse_meshes(forward);
        // Overall ratio and input-shaft target speed of the gear being selected.
        let target_ratio = p.overall_ratio(self.target).unwrap_or(0.0);
        let target_in = target_ratio * carrier;
        let gb = p.gearbox_ratio(self.target).abs().max(1e-9);
        // Matching band at the input shaft: half the dogs' tolerance.
        let band = 0.5 * tol * gb;
        self.grind_rate = 0.0;
        if let ShiftPhase::Dog { stage, t, total, up, from, assist } = self.phase {
            let t = t + dt;
            let total = total + dt;
            let mut next = ShiftPhase::Dog { stage, t, total, up, from, assist };
            let set = |s: DogStage| ShiftPhase::Dog { stage: s, t: 0.0, total, up, from, assist };
            let pedal_done = t >= cb.pedal_time;
            // The assist refuses what a driver would not do: a gear whose input speed is
            // beyond the engine's limit, or of the wrong sense; and gives up on time.
            let refusal = if !assist {
                ShiftRefusal::None
            } else if self.target == -1 && (wrong_way || target_in < -band) {
                // (As in the other boxes the hand pushes on for a moment, here in neutral with the clutch open.)
                if total > p.reverse_push() { Self::why_no_reverse(0.5 * tol, forward) } else { ShiftRefusal::None }
            } else if target_in.abs() > limit {
                ShiftRefusal::OverRev
            } else if target_in < -band {
                ShiftRefusal::WrongDirection
            } else if total > cb.change_timeout {
                ShiftRefusal::Timeout
            } else {
                ShiftRefusal::None
            };
            if refusal != ShiftRefusal::None {
                self.refusal = refusal;
                self.refusals += 1;
                self.assist_cut = false;
                self.dog_clutch = 1.0;
                if self.gear != 0 {
                    // Still in the old gear: stay in it.
                    self.target = self.gear;
                    self.phase = ShiftPhase::Engaged;
                } else {
                    // In neutral: the lever stays there, the clutch released.
                    self.target = 0;
                    self.phase = ShiftPhase::NeutralHeld { from };
                }
            } else {
                // Neutral stage to go to: raise the input with the clutch in if it is
                // below the target; above it, slow it with the engine (clutch in, fuel
                // off) if the target is above idle, else let it coast with the clutch out.
                let to_match = |w: f64| if w < target_in - band || target_in >= idle { DogStage::Match } else { DogStage::Wait };
                match stage {
                    DogStage::Declutch => {
                        if self.gear == 0 {
                            // Already in neutral (a change from the lever held there).
                            next = set(to_match(self.input_omega));
                        } else if pedal_done {
                            self.gear = 0;
                            next = set(to_match(self.input_omega));
                        }
                    }
                    DogStage::Match => {
                        let close = (self.input_omega - target_in).abs() < band;
                        if pedal_done && (close || (target_in < idle && self.input_omega >= target_in)) {
                            next = set(DogStage::Release);
                        }
                    }
                    DogStage::Release => {
                        if pedal_done {
                            next = set(DogStage::Wait);
                        }
                    }
                    // (Nor pushed against reverse's gears while they cannot mesh.)
                    DogStage::Wait | DogStage::Push if assist && wrong_way => next = set(DogStage::Wait),
                    DogStage::Wait => {
                        if (self.input_omega - target_in).abs() < band {
                            next = set(DogStage::Push);
                        } else if self.input_omega < target_in - band {
                            next = set(DogStage::Match);
                        }
                    }
                    DogStage::Push => {
                        if t > cb.push_time {
                            next = if assist {
                                set(DogStage::Wait)
                            } else {
                                self.refusals += 1;
                                if wrong_way {
                                    self.refusal = Self::why_no_reverse(tol, forward);
                                }
                                self.target = 0;
                                ShiftPhase::NeutralHeld { from }
                            };
                        }
                    }
                }
                self.phase = next;
                self.dog_clutch = Self::assist_clutch(cb, next, pedal);
                // Assisted change: throttle shut while the engine is above the new gear's
                // input speed (it falls with the input shaft when the clutch is in).
                if assist && engine_omega > target_in + band {
                    self.assist_cut = true;
                }
            }
        }
        if self.gear != 0 {
            // In gear: the input shaft turns with the output.
            self.input_omega = p.overall_ratio(self.gear).map(|r| r * carrier).unwrap_or(0.0);
            self.update(p, dt, forward);
            return out;
        }
        // ---- Neutral: the input side is a body of its own ----------------------------
        let i_in = cb.input_inertia;
        let cap = p.clutch_capacity * Self::assist_clutch(cb, self.phase, pedal);
        // Clutch: saturated torque between engine and input side, conserving their
        // angular momentum (one step of the constraint, `constraint_tau` not needed: the
        // exchange is solved exactly for this step).
        let i_red = engine_inertia * i_in / (engine_inertia + i_in);
        let j_lock = i_red * (out.engine_omega - self.input_omega);
        let j = j_lock.clamp(-cap * dt, cap * dt);
        let locked = cap > 0.0 && (j - j_lock).abs() < 1e-12;
        self.input_omega += j / i_in;
        out.engine_omega -= j / engine_inertia;
        // Drag on the input side (with the clutch locked it slows the engine too); a
        // Coulomb part that stops the shaft without reversing it.
        let w = self.input_omega;
        let drag = cb.input_drag[0] * (w / 1.0).tanh() + cb.input_drag[1] * w;
        let i_side = if locked { engine_inertia + i_in } else { i_in };
        let dw = (drag * dt / i_side).clamp(-w.abs(), w.abs());
        self.input_omega -= dw;
        if locked {
            out.engine_omega -= dw;
        }
        // The lever pushed: engage when the dogs match, grind while they do not.
        if let ShiftPhase::Dog { stage: DogStage::Push, up, assist, .. } = self.phase {
            let d_in = self.input_omega - target_in;
            let d_dog = d_in / gb;
            let r = target_ratio;
            if d_dog.abs() < tol && !wrong_way {
                // Dogs in mesh: the input side (with the engine if the clutch holds it)
                // and the carrier take one speed, conserving angular momentum referred to
                // the carrier.
                let i_a = if locked { i_side } else { i_in };
                let c_new = (i_a * r * self.input_omega + carrier_inertia * carrier) / (i_a * r * r + carrier_inertia);
                self.input_omega = r * c_new;
                if locked {
                    out.engine_omega = self.input_omega;
                }
                out.carrier_delta = c_new - carrier;
                self.gear = self.target;
                self.engagements += 1;
                self.phase = if assist {
                    self.sync_cut = if up { p.upshift_sync_cut } else { 0.0 };
                    ShiftPhase::Engaging { t: 0.0, total: p.engage_time }
                } else {
                    ShiftPhase::Engaged
                };
            } else {
                // Dog faces rubbing: torque at the dogs against their relative motion;
                // at the input shaft divided by the gearbox ratio, on the carrier the
                // reaction times the overall ratio. Limited to what stops the relative
                // motion within the step.
                let i_a = if locked { i_side } else { i_in };
                let t_in = cb.grind_torque() / gb;
                let i_rel = 1.0 / (1.0 / i_a + r * r / carrier_inertia);
                let j = -(t_in * dt).min(i_rel * d_in.abs()) * d_in.signum();
                self.input_omega += j / i_a;
                if locked {
                    out.engine_omega += j / i_a;
                }
                out.carrier_delta = -j * r / carrier_inertia;
                self.grind_speed = d_dog.abs();
                self.grind_torque = cb.grind_torque();
                self.grind_rate = cb.dogs * d_dog.abs() / std::f64::consts::TAU;
            }
        }
        out
    }

    /// Update the auto-clutch latch from engine and gearbox-input speeds [rad/s].
    pub fn update_clutch(&mut self, p: &DrivelineParams, engine_omega: f64, input_omega: f64, pedal: f64) {
        if self.target == 0 || pedal > 0.5 {
            self.clutch_locked = false;
            self.sync_cut = 0.0;
            return;
        }
        if matches!(self.phase, ShiftPhase::Neutral { .. } | ShiftPhase::Dog { .. }) {
            return; // keep the state through a gear change
        }
        let rpm_e = engine_omega / RPM_TO_RADS;
        let rpm_in = input_omega.abs() / RPM_TO_RADS;
        if rpm_e - rpm_in < p.sync_rpm {
            self.sync_cut = 0.0;
        }
        if rpm_in < p.drive_lo_rpm {
            self.clutch_locked = false;
        } else if rpm_e - rpm_in < p.sync_rpm {
            self.clutch_locked = true;
        }
    }

    /// Clutch engagement factor imposed by the shift sequence.
    pub fn clutch_factor(&self) -> f64 {
        match self.phase {
            ShiftPhase::Engaged => 1.0,
            ShiftPhase::Neutral { .. } => 0.0,
            ShiftPhase::Engaging { t, total } => (t / total).clamp(0.0, 1.0),
            // Without synchromesh: the assisted change's own pedal while still in gear.
            ShiftPhase::Dog { .. } => self.dog_clutch,
            ShiftPhase::NeutralHeld { .. } => 0.0,
        }
    }

    /// Fuel factor (0 during an upshift torque cut and until the clutch synchronises).
    pub fn fuel(&self) -> f64 {
        match self.phase {
            ShiftPhase::Neutral { up: true, .. } => 0.0,
            ShiftPhase::Dog { .. } if self.assist_cut => 0.0,
            _ if self.sync_cut > 0.0 => 0.0,
            _ => 1.0,
        }
    }

    /// During a downshift neutral phase: the gear being selected (for the auto-blip).
    pub fn blip_gear(&self) -> Option<i32> {
        match self.phase {
            // (not while the lever waits to go into reverse)
            ShiftPhase::Neutral { up: false, left } if self.target != 0 && left > 0.0 => Some(self.target),
            // Without synchromesh, assisted change: hold the engine up to the new gear's
            // input speed while the clutch is in and while it is released again (a blip
            // on a downshift; on an upshift only if the engine has fallen below it).
            ShiftPhase::Dog { stage: DogStage::Match | DogStage::Release, assist: true, .. } => Some(self.target),
            _ => None,
        }
    }
}

/// Auto-clutch capacity fraction from engine speed, gearbox input speed and throttle.
pub fn auto_clutch_fraction(p: &DrivelineParams, engine_omega: f64, input_omega: f64, locked: bool) -> f64 {
    let launch = launch_fraction(p, engine_omega);
    let rpm_e = engine_omega / RPM_TO_RADS;
    let rpm_in = input_omega.abs() / RPM_TO_RADS;
    let drive = ((rpm_in - p.drive_lo_rpm) / (p.drive_hi_rpm - p.drive_lo_rpm)).clamp(0.0, 1.0);
    let drive = drive * drive * (3.0 - 2.0 * drive);
    // Anti-stall: never hold the clutch closed with the engine lugged below idle bite.
    let antistall = ((rpm_e - 0.9 * p.drive_lo_rpm) / (0.2 * p.drive_lo_rpm)).clamp(0.0, 1.0);
    let takeup = if locked {
        1.0
    } else {
        let g = (1.0 - (rpm_e - rpm_in) / p.takeup_slip_rpm).clamp(0.0, 1.0);
        g * g
    };
    launch.max(drive * antistall * takeup)
}

/// Launch (engine-speed) part of the auto-clutch capacity: ((rpm − bite)/(full − bite))².
fn launch_fraction(p: &DrivelineParams, engine_omega: f64) -> f64 {
    let l = ((engine_omega / RPM_TO_RADS - p.launch_bite_rpm) / (p.launch_full_rpm - p.launch_bite_rpm)).clamp(0.0, 1.0);
    l * l
}

/// Inputs to the rotational solve. Body order: engine, FL, FR, RL, RR.
#[derive(Clone, Copy, Debug, Default)]
pub struct RotInput {
    pub omega: [f64; 5],
    pub inertia: [f64; 5],
    /// External torques (engine net torque; tyre spin torques on wheels).
    pub torque: [f64; 5],
    /// Overall ratio engine/driven carrier if a gear is engaged.
    pub ratio: Option<f64>,
    pub clutch_capacity: f64,
    /// Axle the gearbox drives (0 front, 1 rear) and its differential.
    pub driven_axle: usize,
    pub diff: DiffKind,
    /// Engaged rigid transfer to the other axle: (its differential, its final-drive ratio
    /// over the driven axle's, see [`Transfer::ratio`]).
    pub coupled: Option<(DiffKind, f64)>,
    /// Centre differential to the other axle, always in (never with `coupled`).
    pub centre: Option<CentreInput>,
    /// The other axle's final drive turns with its wheels while not coupled (a transfer
    /// without free-wheeling hubs, lever out): its carrier spin loss acts.
    pub idle_final: bool,
    pub lsd_preload: f64,
    pub lsd_ramp: f64,
    pub lsd_ramp_coast: f64,
    pub lsd_viscous: f64,
    pub lsd_viscous_max: f64,
    pub brake_capacity: [f64; 4],
    pub tau: f64,
    /// Mesh efficiency in the engaged gear and carrier spin-loss coefficient.
    pub efficiency: f64,
    pub spin_loss: f64,
}

/// A centre differential as the solver sees it (see [`CentreDiff`]).
#[derive(Clone, Copy, Debug)]
pub struct CentreInput {
    /// The other axle's differential.
    pub diff: DiffKind,
    pub driven_share: f64,
    pub viscous: Option<ViscousCoupling>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RotOutput {
    pub domega: [f64; 5],
    /// Clutch torque on the engine (negative when driving).
    pub clutch: f64,
    /// LSD transfer torque per axle (on the left wheel; opposite on the right).
    pub lsd: [f64; 2],
    /// Wind-up torque of the engaged transfer: on the driven axle's carrier; the coupled
    /// carrier gets −ratio times it. With a centre differential the other carrier's torque,
    /// likewise negative while it is driven.
    pub coupling: f64,
    /// Torque of the centre differential's viscous coupling, given to the driven axle's
    /// carrier and taken from the other's.
    pub viscous: f64,
    /// Brake torques on the wheels.
    pub brake: [f64; 4],
    /// Torque delivered by the half-shafts to each wheel (incl. losses; 0 when undriven).
    pub halfshaft: [f64; 4],
    /// Clutch slip speed engine − gearbox input [rad/s].
    pub clutch_slip: f64,
}

const SWEEPS: usize = 16;

/// Body indices (1..=4) of an axle's left and right wheel.
fn axle_bodies(axle: usize) -> [usize; 2] {
    [1 + 2 * axle, 2 + 2 * axle]
}

/// Solve the coupled saturated constraint torques by projected Gauss–Seidel.
pub fn solve_rotation(inp: &RotInput) -> RotOutput {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Plain,
        /// A locking differential, of the axle the gearbox drives (`driven`) or of the
        /// other: capacity from the torque that reaches its carrier.
        Lock { diff: DiffKind, driven: bool },
    }
    #[derive(Clone, Copy)]
    struct Con {
        j: [f64; 5],
        lo: f64,
        hi: f64,
        target: f64,
        meff: f64,
        lambda: f64,
        kind: Kind,
    }
    let inv: [f64; 5] = std::array::from_fn(|i| 1.0 / inp.inertia[i]);
    let mut cons = [Con { j: [0.0; 5], lo: 0.0, hi: 0.0, target: 0.0, meff: 1.0, lambda: 0.0, kind: Kind::Plain }; 9];
    let mut n = 0;
    let mut clutch_idx = None;
    let mut push = |j: [f64; 5], cap: f64, kind: Kind, omega: &[f64; 5]| -> usize {
        let rel: f64 = (0..5).map(|k| j[k] * omega[k]).sum();
        let m: f64 = (0..5).map(|k| j[k] * j[k] * inv[k]).sum();
        cons[n] = Con { j, lo: -cap, hi: cap, target: -rel / inp.tau, meff: 1.0 / m, lambda: 0.0, kind };
        n += 1;
        n - 1
    };
    let dw = axle_bodies(inp.driven_axle);
    let cw = axle_bodies(1 - inp.driven_axle);
    let mut clutch_slip = 0.0;
    if let Some(g) = inp.ratio {
        let mut j = [1.0, 0.0, 0.0, 0.0, 0.0];
        j[dw[0]] = -0.5 * g;
        j[dw[1]] = -0.5 * g;
        if let Some(c) = &inp.centre {
            // The gearbox turns the centre differential's input, the mean of the two
            // carriers weighted by the shares; the same weights share its torque.
            for (w, share) in [(dw, c.driven_share), (cw, 1.0 - c.driven_share)] {
                j[w[0]] = -0.5 * g * share;
                j[w[1]] = -0.5 * g * share;
            }
        }
        clutch_slip = (0..5).map(|k| j[k] * inp.omega[k]).sum();
        if inp.clutch_capacity > 0.0 {
            clutch_idx = Some(push(j, inp.clutch_capacity, Kind::Plain, &inp.omega));
        }
    }
    // Rigid transfer: driven carrier − ratio × coupled carrier = 0, no torque limit.
    let mut coupling_idx = None;
    let mut coupling_j = [0.0; 5];
    if let Some((_, r)) = inp.coupled {
        coupling_j[dw[0]] = 0.5;
        coupling_j[dw[1]] = 0.5;
        coupling_j[cw[0]] = -0.5 * r;
        coupling_j[cw[1]] = -0.5 * r;
        coupling_idx = Some(push(coupling_j, f64::INFINITY, Kind::Plain, &inp.omega));
    }
    let lsd_j = |w: [usize; 2]| {
        let mut j = [0.0; 5];
        j[w[0]] = 1.0;
        j[w[1]] = -1.0;
        j
    };
    let mut lsd_idx = [None; 2];
    // The other axle's differential, while something drives it.
    let other_diff = inp.coupled.map(|c| c.0).or(inp.centre.map(|c| c.diff));
    for (axle, w, diff) in [(inp.driven_axle, dw, Some(inp.diff)), (1 - inp.driven_axle, cw, other_diff)] {
        if let Some(diff) = diff.filter(|d| *d != DiffKind::Open) {
            let kind = Kind::Lock { diff, driven: axle == inp.driven_axle };
            // (The capacity is set in the sweeps.)
            lsd_idx[axle] = Some(push(lsd_j(w), 0.0, kind, &inp.omega));
        }
    }
    let mut brake_idx = [usize::MAX; 4];
    for w in 0..4 {
        if inp.brake_capacity[w] > 0.0 {
            let mut j = [0.0; 5];
            j[w + 1] = 1.0;
            brake_idx[w] = push(j, inp.brake_capacity[w], Kind::Plain, &inp.omega);
        }
    }
    let ratio = inp.ratio.unwrap_or(0.0);
    let mut ext = inp.torque;
    // Per driven final drive: carrier spin loss (opposes carrier rotation, split over its
    // wheels) and the viscous coupling between its two output sides (from the faster to
    // the slower wheel).
    let carrier = 0.5 * (inp.omega[dw[0]] + inp.omega[dw[1]]);
    let other_carrier = 0.5 * (inp.omega[cw[0]] + inp.omega[cw[1]]);
    let mut finals = [(dw, inp.diff, carrier), (cw, DiffKind::Open, 0.0)];
    let mut n_finals = 1;
    // What the gears lose before each axle's differential (the driven axle, the other).
    let mut lost = [0.0; 2];
    if let Some(diff) = other_diff {
        finals[1] = (cw, diff, other_carrier);
        n_finals = 2;
    } else if inp.idle_final {
        finals[1] = (cw, DiffKind::Open, other_carrier);
        n_finals = 2;
    }
    for (&(w, diff, c), lost) in finals[..n_finals].iter().zip(&mut lost) {
        let spin = inp.spin_loss * c;
        *lost = spin;
        ext[w[0]] -= 0.5 * spin;
        ext[w[1]] -= 0.5 * spin;
        if diff == DiffKind::ClutchLsd && inp.lsd_viscous > 0.0 && inp.lsd_viscous_max > 0.0 {
            let tv = inp.lsd_viscous_max * (inp.lsd_viscous * (inp.omega[w[0]] - inp.omega[w[1]]) / inp.lsd_viscous_max).tanh();
            ext[w[0]] -= tv;
            ext[w[1]] += tv;
        }
    }
    // The centre differential's viscous coupling takes from the faster axle and gives to the
    // slower: at most what brings the two to one speed within `tau` (two axles free of the
    // road), so that no file's figures make it overshoot.
    let mut viscous = 0.0;
    if let Some(v) = inp.centre.and_then(|c| c.viscous) {
        let of_axle = |w: [usize; 2]| inp.inertia[w[0]] + inp.inertia[w[1]];
        let (a, b) = (of_axle(dw), of_axle(cw));
        let d = other_carrier - carrier;
        let most = (a * b / (a + b) * d / inp.tau).abs();
        viscous = v.torque(d).clamp(-most, most);
        for (w, t) in [(dw, viscous), (cw, -viscous)] {
            ext[w[0]] += 0.5 * t;
            ext[w[1]] += 0.5 * t;
        }
    }
    let coupled_ratio = inp.coupled.map(|c| c.1).unwrap_or(0.0);
    for pass in 0..2 {
        let mut acc: [f64; 5] = std::array::from_fn(|k| ext[k] * inv[k]);
        for c in cons.iter().take(n) {
            for k in 0..5 {
                acc[k] += c.j[k] * c.lambda * inv[k];
            }
        }
        for _ in 0..SWEEPS {
            for i in 0..n {
                if let Kind::Lock { diff, driven } = cons[i].kind {
                    let tc = clutch_idx.map(|c| cons[c].lambda).unwrap_or(0.0);
                    // Torque into this axle's carrier, positive forwards (the clutch's
                    // torque on the gearbox is −tc: positive when the engine drives).
                    let input = match (&inp.centre, coupling_idx) {
                        (Some(c), _) if driven => -ratio * tc * c.driven_share + viscous,
                        (Some(c), _) => -ratio * tc * (1.0 - c.driven_share) - viscous,
                        // The gearbox's torque less what the engaged transfer takes to the
                        // other axle.
                        (None, None) => -ratio * tc,
                        (None, Some(c)) if driven => -(ratio * tc - cons[c].lambda),
                        (None, Some(c)) => -coupled_ratio * cons[c].lambda,
                    };
                    let cap = match diff {
                        // Its gears carry what is left behind the losses.
                        DiffKind::TorqueSensing { bias, bias_coast } => {
                            let input = input - lost[usize::from(!driven)];
                            DiffKind::bias_share(bias, bias_coast, input) * input.abs()
                        }
                        _ => {
                            let ramp = if tc <= 0.0 { inp.lsd_ramp } else { inp.lsd_ramp_coast };
                            inp.lsd_preload + ramp * input.abs()
                        }
                    };
                    cons[i].lo = -cap;
                    cons[i].hi = cap;
                }
                let c = cons[i];
                let jacc: f64 = (0..5).map(|k| c.j[k] * acc[k]).sum();
                let new = (c.lambda + (c.target - jacc) * c.meff).clamp(c.lo, c.hi);
                let d = new - c.lambda;
                cons[i].lambda = new;
                for k in 0..5 {
                    acc[k] += c.j[k] * d * inv[k];
                }
            }
        }
        if pass == 0 {
            // Load-dependent mesh loss: a fraction of the transmitted torque, opposing
            // carrier rotation, applied as an external torque for the second pass.
            if let Some(c) = clutch_idx {
                let mesh = (1.0 - inp.efficiency) * (ratio * cons[c].lambda).abs();
                let shares = match &inp.centre {
                    None => [(dw, carrier, 1.0), (cw, 0.0, 0.0)],
                    Some(c) => [(dw, carrier, c.driven_share), (cw, other_carrier, 1.0 - c.driven_share)],
                };
                for (i, (w, turning, share)) in shares.into_iter().enumerate().filter(|(_, s)| s.2 > 0.0) {
                    let loss = mesh * share * (turning / 1.0).tanh();
                    lost[i] += loss;
                    ext[w[0]] -= 0.5 * loss;
                    ext[w[1]] -= 0.5 * loss;
                }
            } else {
                break;
            }
        }
    }
    let mut out = RotOutput { clutch_slip, ..Default::default() };
    let mut acc: [f64; 5] = std::array::from_fn(|k| ext[k] * inv[k]);
    for c in cons.iter().take(n) {
        for k in 0..5 {
            acc[k] += c.j[k] * c.lambda * inv[k];
        }
    }
    out.domega = acc;
    if let Some(c) = clutch_idx {
        out.clutch = cons[c].lambda;
    }
    if let Some(c) = coupling_idx {
        out.coupling = cons[c].lambda;
    }
    out.viscous = viscous;
    for a in 0..2 {
        if let Some(l) = lsd_idx[a] {
            out.lsd[a] = cons[l].lambda;
        }
    }
    for w in 0..4 {
        if brake_idx[w] != usize::MAX {
            out.brake[w] = cons[brake_idx[w]].lambda;
        }
    }
    if let Some(c) = &inp.centre {
        out.coupling = viscous + (1.0 - c.driven_share) * ratio * out.clutch;
    }
    // Half-shaft torque = everything acting on a driven wheel except tyre and brake.
    for (axle, w) in [(inp.driven_axle, dw), (1 - inp.driven_axle, cw)] {
        let driven = axle == inp.driven_axle;
        if !driven && inp.coupled.is_none() && inp.centre.is_none() && !inp.idle_final {
            continue;
        }
        // The axle's share of the gearbox's torque.
        let share = match &inp.centre {
            None => 1.0,
            Some(c) if driven => c.driven_share,
            Some(c) => 1.0 - c.driven_share,
        };
        for k in w {
            let mut h = ext[k] - inp.torque[k];
            if driven || inp.centre.is_some() {
                h = h - 0.5 * ratio * out.clutch * share;
            }
            if coupling_idx.is_some() {
                h += coupling_j[k] * out.coupling;
            }
            if lsd_idx[axle].is_some() {
                h = h + if k == w[0] { out.lsd[axle] } else { -out.lsd[axle] };
            }
            out.halfshaft[k - 1] = h;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The roadster, from her file.
    fn roadster() -> crate::CarParams {
        crate::CarFile::of_the_repository("scheggia").params()
    }

    fn base() -> RotInput {
        RotInput {
            omega: [100.0, 10.0, 10.0, 10.0, 10.0],
            inertia: [0.12, 0.55, 0.55, 0.75, 0.75],
            torque: [0.0; 5],
            ratio: None,
            clutch_capacity: 0.0,
            driven_axle: 1,
            diff: DiffKind::ClutchLsd,
            coupled: None,
            centre: None,
            idle_final: false,
            lsd_preload: 40.0,
            lsd_ramp: 0.35,
            lsd_ramp_coast: 0.35,
            lsd_viscous: 0.0,
            lsd_viscous_max: 0.0,
            brake_capacity: [0.0; 4],
            tau: 0.004,
            efficiency: 1.0,
            spin_loss: 0.0,
        }
    }

    /// The rear line's pressure by hand, line 100 bar, cut-in 20 bar, 0.4 beyond it: the whole below the cut-in, 20 + 0.4 x 30 = 32 of 50
    /// bar, 52 of 100. The wheels 50 mm into droop, at 2 bar a centimetre, cut in at 10 bar; far into droop at none, never below. A
    /// share of 1, and no valve, give the pedal's.
    #[test]
    fn rear_valve_by_hand() {
        let v = RearValve { line: 10e6, cut_in: 2e6, share: 0.4, cut_in_per_travel: 20e6 };
        for (brake, travel, passed) in [(0.1, 0.0, 0.1), (0.2, 0.0, 0.2), (0.5, 0.0, 0.32), (1.0, 0.0, 0.52), (0.5, -0.05, 0.26), (0.5, -0.5, 0.2), (0.0, -0.5, 0.0)] {
            assert!((v.passed(brake, travel) - passed).abs() < 1e-12, "{brake} {travel}: {}", v.passed(brake, travel));
        }
        let mut b = BrakeParams { front_max: 1000.0, rear_max: 500.0, rear_valve: None, handbrake_max: 0.0, handbrake_axle: 1 };
        for brake in [0.0, 0.13, 0.5, 1.0] {
            b.rear_valve = None;
            assert_eq!(b.rear_torque(brake, 0.02), brake * 500.0);
            b.rear_valve = Some(RearValve { share: 1.0, ..v.clone() });
            assert!((b.rear_torque(brake, 0.02) - brake * 500.0).abs() < 1e-9);
        }
    }

    #[test]
    fn brake_saturates_and_holds_at_zero_speed() {
        let mut i = base();
        i.brake_capacity = [500.0; 4];
        let o = solve_rotation(&i);
        // Spinning: full capacity opposing rotation.
        assert!((o.brake[0] + 500.0).abs() < 1e-9);
        // Stopped with an external torque below capacity: held exactly.
        i.omega = [100.0, 0.0, 0.0, 0.0, 0.0];
        i.torque = [0.0, 200.0, -300.0, 100.0, 100.0];
        let o = solve_rotation(&i);
        for w in 0..4 {
            assert!(o.domega[w + 1].abs() < 1e-9, "wheel {w} accel {}", o.domega[w + 1]);
        }
    }

    #[test]
    fn locked_clutch_and_open_diff_share_torque() {
        let mut i = base();
        let g = 3.136 * 3.92;
        i.ratio = Some(g);
        i.omega = [g * 10.0, 10.0, 10.0, 10.0, 10.0];
        i.clutch_capacity = 300.0;
        i.torque[0] = 150.0;
        let o = solve_rotation(&i);
        // Rigid: engine accel equals g × carrier accel.
        let carrier = 0.5 * (o.domega[3] + o.domega[4]);
        assert!((o.domega[0] - g * carrier).abs() < 1e-6 * o.domega[0].abs());
        // Effective inertia check: power balance T ω̇-consistent.
        let ieff = 0.12 * g * g + 2.0 * 0.75;
        assert!((carrier - 150.0 * g / ieff).abs() / carrier < 1e-6);
        assert!((o.halfshaft[2] - o.halfshaft[3]).abs() < 1e-6);
        assert_eq!((o.halfshaft[0], o.halfshaft[1]), (0.0, 0.0));
    }

    /// Front drive, gear engaged, clutch locked: engine speed = g × front carrier.
    fn front_drive(diff: DiffKind) -> (RotInput, f64) {
        let mut i = base();
        let g = 3.136 * 3.92;
        i.driven_axle = 0;
        i.diff = diff;
        i.lsd_preload = 0.0;
        i.lsd_ramp = 0.0;
        i.lsd_ramp_coast = 0.0;
        i.ratio = Some(g);
        i.omega = [g * 10.0, 10.0, 10.0, 10.0, 10.0];
        i.clutch_capacity = 300.0;
        i.torque[0] = 150.0;
        (i, g)
    }

    #[test]
    fn open_differential_splits_torque_equally() {
        let (mut i, g) = front_drive(DiffKind::Open);
        // Very different tyre torques on the two driven wheels (one on ice).
        i.torque[1] = -200.0;
        i.torque[2] = -10.0;
        let o = solve_rotation(&i);
        assert!((o.halfshaft[0] - o.halfshaft[1]).abs() < 1e-9 * o.halfshaft[0].abs(), "{:?}", o.halfshaft);
        assert!(o.halfshaft[0] > 0.0);
        // The low-grip wheel accelerates faster; no locking torque.
        assert!(o.domega[2] > o.domega[1]);
        assert_eq!(o.lsd, [0.0, 0.0]);
        // Half-shaft torques add up to the clutch torque through the overall ratio.
        assert!(((o.halfshaft[0] + o.halfshaft[1]) + g * o.clutch).abs() < 1e-9 * (g * o.clutch).abs());
        // Undriven rear: free.
        assert_eq!((o.halfshaft[2], o.halfshaft[3], o.domega[3], o.domega[4]), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn front_driven_axle_accelerates_its_wheels() {
        let (i, g) = front_drive(DiffKind::ClutchLsd);
        let o = solve_rotation(&i);
        let carrier = 0.5 * (o.domega[1] + o.domega[2]);
        assert!(carrier > 0.0);
        assert!((o.domega[0] - g * carrier).abs() < 1e-6 * o.domega[0].abs());
        let ieff = 0.12 * g * g + 2.0 * 0.55;
        assert!((carrier - 150.0 * g / ieff).abs() / carrier < 1e-6);
        assert_eq!((o.domega[3], o.domega[4]), (0.0, 0.0));
        // Same through a rear-drive layout with the axles swapped: mirror image.
        let mut r = i;
        r.driven_axle = 1;
        r.inertia = [0.12, 0.75, 0.75, 0.55, 0.55];
        let q = solve_rotation(&r);
        assert_eq!((q.domega[3], q.domega[4], q.domega[0]), (o.domega[1], o.domega[2], o.domega[0]));
    }

    #[test]
    fn coupled_axles_turn_together_and_wind_up() {
        let (mut i, g) = front_drive(DiffKind::Open);
        i.coupled = Some((DiffKind::Open, 1.0));
        let o = solve_rotation(&i);
        let front = 0.5 * (o.domega[1] + o.domega[2]);
        let rear = 0.5 * (o.domega[3] + o.domega[4]);
        assert!(front > 0.0);
        assert!((front - rear).abs() < 1e-9 * front, "{front} {rear}");
        // Four wheels share the drive: effective inertia includes all of them.
        let ieff = 0.12 * g * g + 2.0 * 0.55 + 2.0 * 0.75;
        assert!((front - 150.0 * g / ieff).abs() / front < 1e-6);
        // Rear wheels driven too: the transfer carries torque to them.
        assert!(o.halfshaft[2] > 0.0 && o.halfshaft[3] > 0.0);
        // Force the rear carrier faster than the front: wind-up torque slows the rear and
        // speeds up the front, driving the difference to zero over `tau`.
        let mut w = i;
        w.torque[0] = 0.0;
        w.ratio = None;
        w.omega = [100.0, 10.0, 10.0, 10.5, 10.5];
        let o = solve_rotation(&w);
        let front = 0.5 * (o.domega[1] + o.domega[2]);
        let rear = 0.5 * (o.domega[3] + o.domega[4]);
        assert!(o.coupling > 0.0, "wind-up {}", o.coupling);
        assert!(front > 0.0 && rear < 0.0);
        assert!(((rear - front) - (-0.5 / w.tau)).abs() < 1e-6 / w.tau, "{front} {rear}");
        // Without the transfer the same speeds give no torque at all.
        w.coupled = None;
        let o = solve_rotation(&w);
        assert_eq!(o.domega, [0.0; 5]);
        // A coupled axle with a different final drive turns at 1/ratio of the driven one.
        let (mut r, _) = front_drive(DiffKind::Open);
        r.coupled = Some((DiffKind::ClutchLsd, 1.1));
        r.omega[3] = 10.0 / 1.1;
        r.omega[4] = 10.0 / 1.1;
        let o = solve_rotation(&r);
        let front = 0.5 * (o.domega[1] + o.domega[2]);
        let rear = 0.5 * (o.domega[3] + o.domega[4]);
        assert!((front - 1.1 * rear).abs() < 1e-9 * front, "{front} {rear}");
    }

    /// Four driven wheels through a centre differential, 47 % to the front, no losses, the
    /// clutch's torque at its limit of 200 Nm whatever the wheels do.
    fn centre_drive(rear: DiffKind, viscous: Option<ViscousCoupling>) -> (RotInput, f64) {
        let mut i = base();
        let g = 2.176 * 3.111;
        i.driven_axle = 0;
        i.diff = DiffKind::Open;
        i.centre = Some(CentreInput { diff: rear, driven_share: 0.47, viscous });
        i.ratio = Some(g);
        i.clutch_capacity = 200.0;
        i.omega = [1000.0, 30.0, 32.0, 36.0, 40.0];
        i.torque = [200.0, -300.0, -310.0, -250.0, -260.0];
        (i, g)
    }

    const COUPLING: ViscousCoupling = ViscousCoupling { torque: 98.0, at_rpm: 100.0, exponent: 0.75, newtonian_rpm: 5.0 };

    #[test]
    fn a_centre_differential_shares_the_torque_whatever_the_speeds() {
        let (mut i, g) = centre_drive(DiffKind::Open, None);
        for omega in [[1000.0, 30.0, 32.0, 36.0, 40.0], [1000.0, 80.0, 10.0, 0.0, 3.0], [1000.0, 0.0, 0.0, 0.0, 0.0]] {
            i.omega = omega;
            let o = solve_rotation(&i);
            let (front, rear) = (o.halfshaft[0] + o.halfshaft[1], o.halfshaft[2] + o.halfshaft[3]);
            assert!((front - 0.47 * g * 200.0).abs() < 1e-9 && (rear - 0.53 * g * 200.0).abs() < 1e-9, "{front} {rear}");
            assert!((o.coupling + rear).abs() < 1e-9);
            assert!((o.halfshaft[0] - o.halfshaft[1]).abs() < 1e-9 && (o.halfshaft[2] - o.halfshaft[3]).abs() < 1e-9);
        }
        // Mesh losses: taken from both axles by their shares.
        i.efficiency = 0.9;
        i.omega = [1000.0, 30.0, 32.0, 36.0, 40.0];
        let o = solve_rotation(&i);
        let (front, rear) = (o.halfshaft[0] + o.halfshaft[1], o.halfshaft[2] + o.halfshaft[3]);
        assert!((front - 0.9 * 0.47 * g * 200.0).abs() < 1e-9 && (rear - 0.9 * 0.53 * g * 200.0).abs() < 1e-9, "{front} {rear}");
    }

    /// The power the gearbox puts in comes out at the wheels but for what the coupling and the
    /// worm gears turn into heat, both of which only ever take power. Closed clutch and
    /// slipping, driving and braking, whichever wheel runs ahead. And the torques it reports are those that move the bodies.
    #[test]
    fn the_centre_differential_makes_no_power() {
        let rear = DiffKind::TorqueSensing { bias: 5.0, bias_coast: 3.0 };
        for viscous in [None, Some(COUPLING)] {
            for omega in [[1000.0, 30.0, 32.0, 36.0, 40.0], [0.0, 30.0, 32.0, 36.0, 40.0], [1000.0, 45.0, 32.0, 21.0, 30.0], [0.0, 45.0, 32.0, 21.0, 20.0]] {
                let (mut i, g) = centre_drive(rear, viscous);
                i.omega = omega;
                let o = solve_rotation(&i);
                let (front, back) = (0.5 * (omega[1] + omega[2]), 0.5 * (omega[3] + omega[4]));
                assert!((o.clutch_slip - (omega[0] - g * (0.47 * front + 0.53 * back))).abs() < 1e-9);
                assert!((i.inertia[0] * o.domega[0] - i.torque[0] - o.clutch).abs() < 1e-9);
                for w in 0..4 {
                    let moved = i.inertia[w + 1] * o.domega[w + 1] - i.torque[w + 1];
                    assert!((moved - o.halfshaft[w]).abs() < 1e-9, "wheel {w}: {moved} {:?}", o.halfshaft);
                }
                let power_in = -o.clutch * g * (0.47 * front + 0.53 * back);
                let power_out: f64 = (0..4).map(|w| o.halfshaft[w] * omega[w + 1]).sum();
                let coupling = o.viscous * (back - front);
                let worms = -o.lsd[1] * (omega[3] - omega[4]);
                assert!(coupling >= 0.0 && worms >= 0.0, "{coupling} {worms}");
                assert_eq!(viscous.is_some(), coupling > 0.0);
                assert!((power_in - power_out - coupling - worms).abs() < 1e-9 * power_in.abs(), "{power_in} {power_out} {coupling} {worms}");
            }
        }
    }

    /// A clutch that holds brings the engine to the mean of the axles' speeds, weighted by the shares, at the constraints' own rate.
    #[test]
    fn a_closed_clutch_turns_the_centre_differentials_input() {
        let (mut i, g) = centre_drive(DiffKind::Open, None);
        i.clutch_capacity = 1e6;
        i.omega = [250.0, 30.0, 32.0, 36.0, 40.0];
        let o = solve_rotation(&i);
        let d = &o.domega;
        let slip_rate = d[0] - g * (0.47 * 0.5 * (d[1] + d[2]) + 0.53 * 0.5 * (d[3] + d[4]));
        assert!(o.clutch_slip.abs() > 1.0 && (slip_rate * i.tau + o.clutch_slip).abs() < 1e-9 * o.clutch_slip.abs(), "{slip_rate} {}", o.clutch_slip);
    }

    #[test]
    fn the_viscous_coupling_follows_its_law() {
        let at = |rpm: f64| COUPLING.torque(rpm * RPM_TO_RADS);
        assert!((at(100.0) - 98.0).abs() < 1e-9);
        assert!((at(-100.0) + 98.0).abs() < 1e-9);
        assert_eq!(at(0.0), 0.0);
        // The power law far above the oil's straight part, the straight line far below it.
        assert!(((at(800.0) / at(400.0)).log2() - 0.75).abs() < 1e-3);
        assert!(((at(0.2) / at(0.1)).log2() - 1.0).abs() < 1e-3);
        let mut last = 0.0;
        for n in 1..2000 {
            let t = at(n as f64 * 0.5);
            assert!(t > last);
            last = t;
        }
    }

    /// Whatever figures a file gives, the coupling brings two free axles to one speed without
    /// overshooting: stepped at the constraints' own time constant, four times the car's step.
    #[test]
    fn a_stiff_viscous_coupling_does_not_overshoot() {
        let stiff = ViscousCoupling { torque: 1e6, at_rpm: 1.0, exponent: 1.0, newtonian_rpm: 1.0 };
        let mut i = base();
        i.diff = DiffKind::Open;
        i.driven_axle = 0;
        i.centre = Some(CentreInput { diff: DiffKind::Open, driven_share: 0.47, viscous: Some(stiff) });
        i.omega = [0.0, 20.0, 20.0, 80.0, 80.0];
        let momentum = |o: &[f64; 5]| (1..5).map(|k| o[k] * base().inertia[k]).sum::<f64>();
        let before = momentum(&i.omega);
        for _ in 0..50 {
            let o = solve_rotation(&i);
            for k in 1..5 {
                i.omega[k] += o.domega[k] * i.tau;
            }
            assert!(i.omega[3] - i.omega[1] > -1e-9, "overshoot: {:?}", i.omega);
        }
        assert!((i.omega[3] - i.omega[1]).abs() < 1e-6);
        assert!((momentum(&i.omega) - before).abs() < 1e-9 * before);
    }

    #[test]
    fn a_torque_sensing_differential_shares_up_to_its_bias() {
        let kind = DiffKind::TorqueSensing { bias: 5.0, bias_coast: 3.0 };
        let (mut i, g) = centre_drive(kind, None);
        // Left wheel behind the right: it gets five parts of six.
        let o = solve_rotation(&i);
        let rear = 0.53 * g * 200.0;
        assert!((o.halfshaft[2] - rear * 5.0 / 6.0).abs() < 1e-9 && (o.halfshaft[3] - rear / 6.0).abs() < 1e-9, "{:?}", o.halfshaft);
        // The engine braking: a torque of the other sense, shared by the other bias, and
        // more of it on the wheel that runs ahead.
        i.omega[0] = 0.0;
        let o = solve_rotation(&i);
        assert!((o.halfshaft[3] / o.halfshaft[2] - 3.0).abs() < 1e-9 && o.halfshaft[3] < 0.0, "{:?}", o.halfshaft);
        // The gears' losses come before it: it shares what is left of the torque, in the same ratio.
        for (engine, bias) in [(1000.0, 5.0), (0.0, 1.0 / 3.0)] {
            let mut lossy = i;
            (lossy.efficiency, lossy.spin_loss, lossy.omega[0]) = (0.9, 0.05, engine);
            let o = solve_rotation(&lossy);
            assert!((o.halfshaft[2] / o.halfshaft[3] - bias).abs() < 1e-6, "{engine}: {:?}", o.halfshaft);
        }
        // At one speed, the road asking unlike torques within the bias: they stay together.
        i.omega = [1000.0, 30.0, 30.0, 30.0, 30.0];
        i.torque = [200.0, 0.0, 0.0, -500.0, -250.0];
        let o = solve_rotation(&i);
        assert!((o.domega[3] - o.domega[4]).abs() < 1e-6, "{:?}", o.domega);
        assert!((o.halfshaft[2] - o.halfshaft[3] - 250.0).abs() < 1e-6);
        // No torque in, none to share: a plain open differential.
        i.clutch_capacity = 0.0;
        let o = solve_rotation(&i);
        assert_eq!((o.halfshaft[2], o.halfshaft[3]), (0.0, 0.0));
        // The coupling's torque counts as the axle's input too.
        i.centre.as_mut().unwrap().viscous = Some(COUPLING);
        i.omega = [1000.0, 40.0, 40.0, 30.0, 31.0];
        let o = solve_rotation(&i);
        assert!(o.viscous < 0.0 && (o.halfshaft[2] / o.halfshaft[3] - 5.0).abs() < 1e-9, "{:?}", o.halfshaft);
    }

    #[test]
    fn differentials_that_cannot_be_are_refused() {
        let ts = |bias, bias_coast| DiffKind::TorqueSensing { bias, bias_coast };
        assert!(ts(1.0, 5.0).fault().is_none());
        assert!(ts(0.9, 5.0).fault().is_some() && ts(5.0, f64::NAN).fault().is_some());
        let centre = |driven_share, exponent| CentreDiff {
            drive: FinalDrive { diff: ts(5.0, 5.0), mount: DiffMount::Axle },
            driven_share,
            final_drive: 2.263,
            input_axis: Vector3::x(),
            shaft_inertia: 0.0,
            viscous: Some(ViscousCoupling { exponent, ..COUPLING }),
        };
        assert_eq!(centre(0.47, 0.75).fault(), None);
        assert!(centre(1.0, 0.75).fault().is_some() && centre(0.47, 0.0).fault().is_some());
        let mut layout = roadster().drive;
        assert_eq!(layout.fault(true), None);
        layout.centre = Some(centre(0.47, 0.75));
        assert_eq!(layout.fault(false), None);
        assert!(layout.fault(true).is_some());
    }

    #[test]
    fn neutral_from_any_gear_and_mid_change() {
        let p = roadster().driveline;
        for start in [-1, 1, 3, 5] {
            let mut g = Gearbox::new(start);
            g.clutch_locked = true;
            g.neutral();
            g.update(&p, 0.001, Forward::default());
            assert_eq!((g.gear, g.target, g.phase), (0, 0, ShiftPhase::Engaged));
            assert!(!g.clutch_locked);
            // The next shift up from neutral is first gear.
            g.shift(&p, true);
            assert_eq!(g.target, 1);
        }
        let mut g = Gearbox::new(2);
        g.shift(&p, true);
        g.neutral();
        for _ in 0..500 {
            g.update(&p, 0.001, Forward::default());
        }
        assert_eq!((g.gear, g.target, g.phase), (0, 0, ShiftPhase::Engaged));
    }

    #[test]
    fn upshift_keeps_fuel_cut_until_the_clutch_synchronises() {
        let p = roadster().driveline;
        let w = |rpm: f64| rpm * RPM_TO_RADS;
        let mut g = Gearbox::new(1);
        g.clutch_locked = true;
        g.shift(&p, true);
        assert_eq!(g.fuel(), 0.0);
        // Through the neutral phase into engagement: still cut while the engine is above
        // the new gear's input speed.
        let mut t = 0.0;
        while t < p.upshift_cut + 0.01 {
            g.update(&p, 0.001, Forward::default());
            g.update_clutch(&p, w(7000.0), w(4200.0), 0.0);
            t += 0.001;
        }
        assert_eq!(g.gear, 2);
        assert_eq!(g.fuel(), 0.0);
        // Synchronised: fuel back.
        g.update(&p, 0.001, Forward::default());
        g.update_clutch(&p, w(4250.0), w(4200.0), 0.0);
        assert_eq!(g.fuel(), 1.0);
        // Never longer than the limit, even if it never synchronises.
        let mut g = Gearbox::new(1);
        g.shift(&p, true);
        for _ in 0..((p.upshift_cut + p.upshift_sync_cut) / 0.001) as usize + 2 {
            g.update(&p, 0.001, Forward::default());
            g.update_clutch(&p, w(7000.0), w(4200.0), 0.0);
        }
        assert_eq!(g.fuel(), 1.0);
    }

    #[test]
    fn auto_clutch_takes_up_drive_without_dumping() {
        let p = roadster().driveline;
        let w = |rpm: f64| rpm * RPM_TO_RADS;
        // Launch: engine at 2800 rpm, gearbox input at 1100 rpm, not yet synchronised →
        // only the engine-speed (launch) capacity, no step to full drive engagement.
        let launch = auto_clutch_fraction(&p, w(2800.0), w(1100.0), false);
        let expect = ((2800.0 - p.launch_bite_rpm) / (p.launch_full_rpm - p.launch_bite_rpm)).powi(2);
        assert!((launch - expect).abs() < 1e-12, "{launch} vs {expect}");
        // Take-up grows as the slip falls; full once synchronised and latched.
        let a = auto_clutch_fraction(&p, w(2600.0), w(2000.0), false);
        let b = auto_clutch_fraction(&p, w(2200.0), w(2000.0), false);
        assert!(a < b && b < 1.0, "{a} {b}");
        assert_eq!(auto_clutch_fraction(&p, w(2050.0), w(2000.0), true), 1.0);
        // Latch: closes at sync, opens below the drive band.
        let mut g = Gearbox::new(2);
        g.update_clutch(&p, w(3000.0), w(2000.0), 0.0);
        assert!(!g.clutch_locked);
        g.update_clutch(&p, w(2050.0), w(2000.0), 0.0);
        assert!(g.clutch_locked);
        g.update_clutch(&p, w(1200.0), w(1200.0), 0.0);
        assert!(g.clutch_locked);
        g.update_clutch(&p, w(950.0), w(900.0), 0.0);
        assert!(!g.clutch_locked);
    }
}
