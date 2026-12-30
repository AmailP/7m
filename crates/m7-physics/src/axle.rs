//! Suspension kinds. Each kind turns its geometry into what the car model is built from:
//! rigid unsprung assemblies located by pin-ended links and plane rows ([`AssemblyDef`],
//! solved by the generic linkage solver in [`crate::suspension`]), the spring and damper
//! units (each between a point on an assembly and the body: a coil-over or damper to a
//! frame node, a leaf spring to its eye and shackle), and the frame nodes that react an
//! anti-roll bar, if the kind has one. The car model only sees those, so a new kind plugs
//! in here without touching the stepping code.
//!
//! Wheels and coordinates: every wheel has one generalised coordinate, the chassis-Y
//! travel of its centre. An independent kind gives one assembly per wheel (one
//! coordinate each); a beam axle gives one assembly carrying both wheels (two
//! coordinates, heave and roll), so `links + coordinates = 6` per assembly.
//!
//! Kinds:
//! * [`DoubleWishbone`]: 5 links, 1 coordinate per corner. The spring, with the damper in it,
//!   bears on the lower ball joint; or on the upper one, and the damper may stand by itself. A seat
//!   on either arm is said by the arm's lever.
//! * [`DeDion`]: 4 links, 2 coordinates.
//! * [`MacPherson`]: one assembly per wheel (hub carrier + strut tube), lower arm (2
//!   links), tie rod (1 link) and the strut top mount held on the strut axis (2 plane
//!   rows), 1 coordinate. The top mount takes the strut's side load; the strut's sliding
//!   friction follows from it (see [`StrutFriction`]).
//! * [`LeafAxle`]: rigid axle on two longitudinal leaf springs, 4 rows, 2 coordinates.
//!   Each leaf is its kinematic equivalent: the front half as a link from a point 1/4 of
//!   the way from the front eye to the seat (the SAE three-link model's front link, 3/4
//!   of the half length), a lateral plane row at the eyes' height (the leaves' lateral
//!   stiffness), and a windup row parallel to the leaf links below the seats, which
//!   keeps the axle's pitch (a rigid stand-in for the leaves' windup stiffness: the axle
//!   has two coordinates). The leaves' vertical rate is a spring unit with inter-leaf
//!   Coulomb friction, reacted at the eye and the shackle; the dampers are separate.
//!   With [`crate::driveline::DiffMount::Axle`] the drive reaction acts on the axle and
//!   goes into the body through these rows. The fixed eye may be ahead of the axle (a rear
//!   axle's usual place) or behind it, with the shackle at the other end: every formula takes
//!   the eye's and the shackle's distance from the seat with its sign, so "front" above reads
//!   "the fixed eye's" on such an axle.
//! * [`SteeredLeafAxle`]: the same axle with a steering knuckle at each end ([`Knuckles`]):
//!   the wheels turn about inclined pins by the angles a drag link and a track rod give
//!   them (see [`crate::knuckle`]). Same rows and coordinates; a coordinate is then the
//!   height of the wheel's centre as it stands straight ahead, a point of the axle.
//! * [`TransverseLeaf`]: a transverse leaf spring that is also the lower locating member of
//!   both front wheels, with upper wishbones; 5 rows, 1 coordinate per corner. Each half
//!   of the leaf is its kinematic equivalent: a lower "wishbone" of two links from an
//!   equivalent pivot on the leaf (the leaf's stiffness in its own plane taken as rigid)
//!   to the eye on the kingpin carrier. The leaf's vertical rate acts at each eye (heave
//!   rate), reacted at the two mounts in the lever proportions of a beam overhanging its
//!   supports; a leaf mounted at two points is stiffer in roll than in heave, which is an
//!   anti-roll coupling between the two eyes (reacted at the mounts too). See the type.
//! * [`SemiTrailing`]: semi-trailing arm, one assembly per wheel: the arm turns about the
//!   axis through its two pivots (3 plane rows hold the inner pivot, 2 hold the outer one
//!   on the axis), 1 coordinate. A coil spring and a separate damper; the half shaft has
//!   joints and slides, so it does not locate the wheel.
//! * [`TwistBeam`]: two trailing arms joined by a torsionally soft cross beam ahead of the
//!   wheel centres; one assembly per half (arm, half beam, hub and wheel), held at its
//!   bush by 3 plane rows, 1 coordinate; the two halves' poses depend on both wheels'
//!   travels and are solved together (see [`crate::twist`]). Coil spring and separate
//!   damper on each arm; the beam's torsion is the axle's own anti-roll stiffness.
//! * [`FourLink`]: rigid (live) axle located by four pin-ended links, two lower trailing
//!   arms and two upper arms angled inward to the differential housing (they give the
//!   lateral location; no Panhard rod), 4 links, 2 coordinates. Coil springs on the lower
//!   arms (each reaches the axle in the arm's lever ratio, the arm's front pivot taking
//!   the rest), separate dampers on the axle. Anti-squat, wind-up, roll steer and the roll
//!   centre follow from the links; with [`crate::driveline::DiffMount::Axle`] the drive
//!   reaction acts on the axle and goes into the body through them.
//! * [`PanhardAxle`]: rigid (live) axle on two trailing arms under it, two near-parallel
//!   torque rods over it (one link in the middle stands for the pair) and a Panhard rod
//!   across, which alone holds it sideways and is the one part of the kinds here that is not
//!   mirrored; 4 links, 2 coordinates. Coil springs and dampers stand on the trailing arms,
//!   each reaching the axle in its own lever ratio, the arm's front pivot taking the rest.
//!   The roll axis runs parallel to the arms through the point where the Panhard rod
//!   crosses the car's middle.
//! * [`TwinTrailingArm`]: two trailing arms of equal length, one above the other, each
//!   turning about a transverse axis (a torsion tube's end) and carrying the kingpin
//!   carrier on a pin at its rear end; 5 links, 1 coordinate. The arms and the carrier
//!   form a parallelogram in side view: the carrier moves on an arc without turning, so
//!   the wheel keeps its camber and caster to the body and its track. Each arm's end is
//!   held on a circle about its axis by two links from two points on that axis; the tie
//!   rod is the fifth. The torsion bars in the tubes act on the arms' angle
//!   ([`UnitLaw::Torsion`]); a separate damper.
//! * [`SwingAxle`]: a swing half-axle (the axle tube, pivoting at the gearbox) located
//!   fore and aft by a trailing spring plate, one assembly per wheel. The tube's inner
//!   end is a spherical joint (3 plane rows); the spring plate's root, on the end of a
//!   transverse torsion bar, is held fore and aft and up and down (2 plane rows) and is
//!   free sideways (the plate is a thin blade, soft across its plane), so the wheel turns
//!   about the line through the tube's inner joint and the plate's root, 1 coordinate.
//!   The torsion bar acts on the plate's angle about its own axis ([`UnitLaw::Torsion`]);
//!   a separate damper. Optional spur reduction gears in the hub (`hub_ratio`): the half
//!   shaft enters the gear case above the wheel centre and the case reacts the gears'
//!   torque on the axle (see `Axle::hub_reduction`).

use serde::{Deserialize, Serialize};
use crate::chassis::FlexTable;
use crate::frame::FrameModel;
use crate::knuckle::{KnucklePair, Knuckles};
use crate::suspension::{build_assembly, AssemblyDef, LinkDef, LineRow, MAX_COORDS, MAX_LINKS};
use nalgebra::{Matrix3, Vector3};

/// One of a double wishbone's two ball joints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Joint {
    #[default]
    Lower,
    Upper,
}

impl Joint {
    fn is_lower(&self) -> bool {
        *self == Joint::Lower
    }
}

/// A damper that stands beside its spring: its mount on the unsprung assembly (an arm's outer
/// end, at its ball joint) and its frame node (base name). The castor setting does not move it
/// (a few millimetres at most: left out).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeparateDamper {
    pub body: Vector3<f64>,
    pub node: String,
}

/// Double-wishbone corner (right-hand side given; the left is the mirror image).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoubleWishbone {
    pub wheel_centre: Vector3<f64>,
    pub lower_ball_joint: Vector3<f64>,
    pub upper_ball_joint: Vector3<f64>,
    pub tie_rod_outer: Vector3<f64>,
    /// Frame node names (without side suffix) of the inner pivots.
    pub lower_front_node: String,
    pub lower_rear_node: String,
    pub upper_front_node: String,
    pub upper_rear_node: String,
    /// Tie-rod inner end: frame node (the rack mount on a steered axle) and the joint's
    /// offset from it, rack centred. On the front axle the inner end moves with the rack.
    pub rack_node: String,
    pub tie_rod_inner_offset: Vector3<f64>,
    /// Coil-over: frame node at the top; the bottom is on the lower ball joint (or on the upper:
    /// `spring_at`).
    pub coilover_node: String,
    /// A spring seated on the arm inboard of the ball joint: the arm's inner node,
    /// which shares the unit's reaction by the seat's lever ratio along chassis Z (the top
    /// node straight above the seat; see `SpringMount`). None: all of it at the top.
    pub coilover_second: Option<String>,
    /// The ball joint the spring bears on, and with it the arm its seat is on. `coilover_second`
    /// is a node of the same arm's.
    #[serde(default, skip_serializing_if = "Joint::is_lower")]
    pub spring_at: Joint,
    /// A damper of its own, with the stops on it. None: it is inside the spring, on one line with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damper: Option<SeparateDamper>,
    /// Unsprung assembly (upright, hub, brake, wheel, tyre, share of links).
    pub mass: f64,
    pub cg: Vector3<f64>,
    /// Principal inertia about the CG (non-spinning parts), chassis axes [kg m²].
    pub inertia: Vector3<f64>,
}

/// de Dion axle: a tube joining the two hub carriers, the final drive on the body (right-
/// hand points given; mirrored where paired).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// Frame nodes (without side suffix) that take the moment of an anti-roll bar between the
    /// tube and the body: its mounts, and a second pair off their line. None: no bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_nodes: Option<(String, String)>,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Sliding friction of a strut. The strut's side load (the force the top mount takes
/// perpendicular to the strut axis) is carried inside the strut as a couple between the
/// rod guide and the piston: guide force `F (a + b)/b`, piston force `F a/b`, with `a`
/// the top mount to rod guide and `b` the rod guide to piston distance (both change with
/// the stroke). The friction is `mu` times the sum, opposing the sliding speed
/// (regularised over `v0`, so it only ever dissipates). The damper's own seal drag is in
/// its damping.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrutFriction {
    pub mu: f64,
    /// Top mount to rod guide and rod guide to piston at design ride height [m].
    pub top_to_guide: f64,
    pub guide_to_piston: f64,
    /// Regularisation speed [m/s].
    pub v0: f64,
}

/// MacPherson strut corner (right-hand side given; the left is the mirror image). The
/// strut tube is rigid with the hub carrier; its axis runs from `strut_lower` through
/// the top mount (frame node `top_node`), about which it steers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacPherson {
    pub wheel_centre: Vector3<f64>,
    pub lower_ball_joint: Vector3<f64>,
    pub tie_rod_outer: Vector3<f64>,
    /// Frame node names (without side suffix) of the lower arm's inner pivots.
    pub lower_front_node: String,
    pub lower_rear_node: String,
    /// Tie-rod inner end: rack mount node and the joint's offset from it, rack centred.
    pub rack_node: String,
    pub tie_rod_inner_offset: Vector3<f64>,
    /// Strut top mount (frame node) and a second point on the strut axis, on the tube.
    pub top_node: String,
    pub strut_lower: Vector3<f64>,
    /// Lower spring seat on the strut tube: the coil spring and damper act from here to
    /// the top mount.
    pub spring_seat: Vector3<f64>,
    pub friction: StrutFriction,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Rigid axle on longitudinal leaf springs, overslung or underslung (right-hand points
/// given; mirrored where paired). See the module header for the kinematic equivalent.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeafAxle {
    pub wheel_centre: Vector3<f64>,
    /// Centre of the right leaf's seat on the axle (clamp plate).
    pub seat: Vector3<f64>,
    /// Frame nodes (without side suffix) of the fixed eye's hanger (ahead of the axle or
    /// behind it) and the shackle's hanger, at the other end. The leaf runs from the eye to the shackle through the seat.
    pub eye_node: String,
    pub shackle_node: String,
    /// Centre frame node that takes the windup row, and the windup row's depth below the
    /// seats [m].
    pub windup_node: String,
    pub windup_drop: f64,
    /// Vertical rate of one leaf at its seat [N/m].
    pub leaf_rate: f64,
    /// Inter-leaf (Coulomb) friction as a fraction of the leaf's load, and its
    /// regularisation speed [m/s].
    pub interleaf_friction: f64,
    pub friction_v0: f64,
    /// Moment with which the axle's two leaves resist its tilt against the frame by their own
    /// twist, clamped flat to the axle and held level at their eyes [Nm/rad], beside what their
    /// rates give over their distance. Zero, or left out: the leaves twist freely.
    #[serde(default, skip_serializing_if = "crate::car_file::is_zero")]
    pub leaf_twist: f64,
    /// Damper: lower mount on the axle and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Rigid axle on longitudinal leaf springs that steers: a [`LeafAxle`] with a knuckle at each
/// end. Its mass, mass centre and inertia are with the knuckles and wheels straight ahead.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteeredLeafAxle {
    pub axle: LeafAxle,
    pub knuckles: Knuckles,
}

/// Transverse leaf front suspension (right-hand side given; the left is the mirror image).
///
/// The leaf runs across the car below the wheel centres; it is held by two mounts at
/// `±clamp` (frame nodes `clamp_node`), each a support the leaf can rotate on (rubber
/// pads), and its eyes carry the lower ends of the kingpin carriers. Upper wishbones and a
/// tie rod locate the rest; the dampers are separate.
///
/// Kinematics: the leaf outboard of a mount bends as a cantilever plus the rotation of the
/// part between the mounts; its eye moves on an arc about a point a fraction
/// `pivot_fraction` of the way from the mount to the eye (la Piera's file works one out). The eye is
/// located fore and aft by the leaf's width (taken as rigid): two links from points
/// `link_spread` ahead and behind that pivot to the eye.
///
/// Rates: a leaf supported at two points bends between them with a uniform moment in
/// heave (both eyes up) but in an S in roll (one up, one down), so it is stiffer in roll.
/// With `y` the eyes' vertical travel relative to the body, its energy is
/// `½ k_h (y_l² + y_r²) + ½ k_c (y_l − y_r)²`: `leaf_rate` = k_h at each eye (a spring
/// unit at the eye, reacted at the two mounts), `leaf_coupling` = k_c (an anti-roll
/// coupling between the eyes, reacted at the mounts). Roll rate per eye k_h + 2 k_c.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransverseLeaf {
    pub wheel_centre: Vector3<f64>,
    /// Leaf eye on the kingpin carrier (lower pivot of the carrier).
    pub lower_joint: Vector3<f64>,
    pub upper_ball_joint: Vector3<f64>,
    pub tie_rod_outer: Vector3<f64>,
    /// Frame node (without side suffix) of the leaf's mount on each side, and of the
    /// crossmember's end that carries it.
    pub clamp_node: String,
    pub rail_node: String,
    /// Equivalent pivot of the leaf half, as a fraction of the way from the mount to the
    /// eye, and the fore-aft half spacing of its two equivalent links [m].
    pub pivot_fraction: f64,
    pub link_spread: f64,
    pub upper_front_node: String,
    pub upper_rear_node: String,
    /// Tie-rod inner end: steering linkage node and the joint's offset from it.
    pub rack_node: String,
    pub tie_rod_inner_offset: Vector3<f64>,
    /// Leaf heave rate at each eye [N/m] and the eyes' coupling [N/m] (see above).
    pub leaf_rate: f64,
    pub leaf_coupling: f64,
    /// Inter-leaf (Coulomb) friction as a fraction of the heave unit's load, and its
    /// regularisation speed [m/s].
    pub interleaf_friction: f64,
    pub friction_v0: f64,
    /// Damper: lower mount on the carrier and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Semi-trailing arm (right-hand side given; the left is the mirror image): the arm and
/// hub turn about the axis through two pivots on the body (`inner_node`, `outer_node`),
/// swept against the car's transverse axis. Coil spring and separate damper between the
/// arm and the body.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemiTrailing {
    pub wheel_centre: Vector3<f64>,
    pub inner_node: String,
    pub outer_node: String,
    /// Coil spring: seat on the arm and top frame node (base name).
    pub spring_body: Vector3<f64>,
    pub spring_node: String,
    /// Damper: lower mount on the arm and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    /// Frame nodes (without side suffix) that take the moment of an anti-roll bar between the arms and the body: its mounts, and a
    /// second pair off their line. None: no bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_nodes: Option<(String, String)>,
    /// Arm, hub, brake, wheel and tyre, outer half of the half shaft, shares of spring and
    /// damper.
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Twist-beam axle (right-hand side given; the left is the mirror image): two trailing
/// arms pivoting on body bushes, welded to a cross beam that is stiff in bending and soft
/// in torsion. See [`crate::twist`] for the kinematics and the force solve.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwistBeam {
    pub wheel_centre: Vector3<f64>,
    /// Frame node (without side suffix) at the arm's pivot bush centre.
    pub bush_node: String,
    /// The beam section's shear centre at the car's centreline (design position; z = 0):
    /// in roll each half turns about the line from its bush to this point.
    pub shear_centre: Vector3<f64>,
    /// Torsion rate of the beam between the arms [Nm/rad], with anything that twists
    /// with it (a bar inside it).
    pub torsion_rate: f64,
    /// Fore-aft (radial) rate of each arm's bush [N/m]: the axle's compliance steer about
    /// the middle of the bush line. Zero: rigid bushes.
    pub bush_radial_rate: f64,
    /// Coil spring: seat on the arm and top frame node (base name).
    pub spring_body: Vector3<f64>,
    pub spring_node: String,
    /// Damper: lower mount on the arm and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    /// On a beam that can have a round anti-roll bar welded inside it: what the bar's
    /// diameter is worked out from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_bar: Option<InnerBar>,
    /// One half: arm, half the beam, stub axle, hub, brake, wheel and tyre, shares of
    /// spring and damper.
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// A solid round bar inside a twist beam, twisting with it: the beam's torsion rate is the
/// beam's own plus the bar's.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InnerBar {
    /// Torsion rate of the beam without a bar [Nm/rad].
    pub beam_rate: f64,
    /// Length of the bar that twists [m].
    pub length: f64,
}

impl TwistBeam {
    /// Diameter of the bar inside the beam [m] (0: none), if the beam can have one.
    pub fn bar_diameter(&self) -> Option<f64> {
        let b = self.inner_bar.as_ref()?;
        let extra = (self.torsion_rate - b.beam_rate).max(0.0);
        Some((extra / crate::springs::bar_rate(1.0, b.length)).powf(0.25))
    }

    /// Weld in a bar of this diameter [m].
    pub fn set_bar_diameter(&mut self, d: f64) {
        if let Some(b) = &self.inner_bar {
            self.torsion_rate = b.beam_rate + crate::springs::bar_rate(d, b.length);
        }
    }
}

/// Four-link rigid (live) axle (right-hand points given; mirrored where paired): two lower
/// trailing arms from the body forward of the axle to brackets under the axle tubes, and
/// two upper arms from the top of the differential housing forward and outward to the
/// body. Every arm is a pin-ended link (its rubber bushes taken as spherical joints, their
/// compliance left out). With the wheels' heights given, the four links fix the axle's
/// fore-aft and lateral position, its pitch (wind-up) and its yaw (roll steer).
///
/// Coil spring on each lower arm: the arm is a lever about its front pivot, so the spring
/// reaches the axle at the arm's axle end in the lever ratio `f` (the seat's distance from
/// the pivot over the axle end's, along X) and the pivot takes the rest. The unit acts at
/// the arm's axle end towards the point `(1 − w) top + w pivot`, `w = −(1 − f)/f` (see
/// `SpringMount`), which with the spring's top node straight above its seat and the arm in
/// one vertical plane along X is a vertical line through the axle end; its rate is the
/// spring's referred there, k f² (`CoilOver::rate` of this axle). The reactions are the
/// spring's own force at its top and −(1 − f)/f of it at the pivot. Damping and stops are
/// in the separate dampers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FourLink {
    pub wheel_centre: Vector3<f64>,
    /// Lower arm: its bush on the axle and the frame node (base name) of its front pivot.
    pub lower_axle: Vector3<f64>,
    pub lower_node: String,
    /// Upper arm: its bush on the differential housing and the frame node (base name) of
    /// its body end.
    pub upper_axle: Vector3<f64>,
    pub upper_node: String,
    /// Frame node (base name) of the coil spring's top, straight above its seat on the
    /// lower arm, in the arm's vertical plane.
    pub spring_node: String,
    /// Damper: lower mount on the axle and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    /// Axle housing with the differential, half shafts, hubs, brakes, wheels and tyres,
    /// shares of the links, springs and dampers.
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Rigid (live) axle on two trailing arms, two torque rods and a Panhard rod (right-hand
/// points given and mirrored, the Panhard rod as it stands). Every rod is a pin-ended link,
/// its bushes taken as spherical joints and their compliance left out.
///
/// The torque rods run fore and aft over the axle, one a side, near-parallel, and keep it
/// from turning with the wheels' torque. The arms' and both rods' lengths would be one more
/// than the axle's freedom allows: the real one rolls because the bushes give. So one link
/// in the car's middle stands for the pair, from the middle of the two body ends to the
/// middle of the two axle ends; what the bushes add to the roll stiffness is left out.
///
/// Spring and damper stand on the trailing arm: the arm is a lever about its front pivot, so
/// each reaches the axle at the arm's axle end in its lever ratio `f` (its seat's distance
/// from the pivot over the axle end's, along X; above 1 behind the axle), and the pivot takes
/// the rest. As in [`FourLink`], each unit acts at the arm's axle end towards the point
/// between its top and the pivot that is straight above the axle end, with its rate times f²
/// (the axle's `CoilOver`): the body then has the unit's own force at its top and `f − 1` of
/// it at the pivot. The tops stand straight above their seats on the arm.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanhardAxle {
    pub wheel_centre: Vector3<f64>,
    /// Trailing arm: its bush on the axle and the frame node (base name) of its front pivot.
    pub arm_axle: Vector3<f64>,
    pub arm_node: String,
    /// Torque rod: its bush on the axle and the frame node (base name) of its body end.
    pub rod_axle: Vector3<f64>,
    pub rod_node: String,
    /// Panhard rod, not mirrored: its bush on the axle and the frame node (full name) of its
    /// body end, on the other side.
    pub panhard_axle: Vector3<f64>,
    pub panhard_node: String,
    /// Frame node (base name) of the coil spring's top.
    pub spring_node: String,
    /// Frame node (base name) of the damper's top.
    pub damper_node: String,
    /// Axle housing with the differential, half shafts, hubs, brakes, wheels and tyres,
    /// shares of the arms, rods, springs and dampers.
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Twin trailing arms (right-hand side given; the left is the mirror image). The kingpin
/// runs from `lower_joint` to `upper_joint` on the carrier, which each arm carries on a
/// pin at its rear end (the pin's centre and the kingpin's end taken as one point). Each
/// arm turns about a transverse (chassis Z) axis through its frame node; the arm's
/// vector from its axis to its joint must be the same for both arms (equal and parallel
/// arms: a parallelogram).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwinTrailingArm {
    pub wheel_centre: Vector3<f64>,
    pub upper_joint: Vector3<f64>,
    pub lower_joint: Vector3<f64>,
    pub tie_rod_outer: Vector3<f64>,
    /// Frame nodes (without side suffix) at the arms' pivots (the torsion tubes' ends).
    pub upper_pivot_node: String,
    pub lower_pivot_node: String,
    /// Distance [m] from each pivot, inward along its axis, to the second point the arm's
    /// end is held from (any point on the axis gives the same circle; far apart for a
    /// well-conditioned pair of rows).
    pub axis_span: f64,
    /// Tie-rod inner end: steering linkage node and the joint's offset from it.
    pub rack_node: String,
    pub tie_rod_inner_offset: Vector3<f64>,
    /// Torsion rate of the bars acting on one wheel's arms together [Nm/rad] (both arms
    /// turn through the same angle). It acts as one unit on the lower arm's end.
    pub torsion_rate: f64,
    /// Damper: lower mount on the carrier and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    /// Carrier, stub axle, hub, drum, wheel and tyre, shares of the arms and the damper.
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// Swing half-axle with a trailing spring plate (right-hand side given; the left is the
/// mirror image). The assembly is the axle tube with the half shaft, the hub (and its
/// reduction gear case), the brake, the wheel and the spring plate bolted to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwingAxle {
    pub wheel_centre: Vector3<f64>,
    /// Frame node (base name) at the axle tube's inner joint on the gearbox casing.
    pub inner_node: String,
    /// Frame node (base name) at the spring plate's root, on the torsion bar's outer end.
    pub plate_node: String,
    /// The spring plate's rear end, where it is bolted to the hub's casing.
    pub plate_end: Vector3<f64>,
    /// Torsion rate of the bar [Nm/rad] (about chassis Z at the plate's root).
    pub torsion_rate: f64,
    /// Damper: lower mount on the assembly and top frame node (base name).
    pub damper_body: Vector3<f64>,
    pub damper_node: String,
    /// Spur reduction gears in the hub: wheel speed is the half shaft's over this ratio,
    /// in the opposite sense (one external mesh). None: the half shaft drives the hub.
    pub hub_ratio: Option<f64>,
    pub mass: f64,
    pub cg: Vector3<f64>,
    pub inertia: Vector3<f64>,
}

/// The kinds of suspension an axle can have.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Suspension {
    DoubleWishbone(DoubleWishbone),
    DeDion(DeDion),
    MacPherson(MacPherson),
    LeafAxle(LeafAxle),
    SteeredLeafAxle(SteeredLeafAxle),
    TransverseLeaf(TransverseLeaf),
    SemiTrailing(SemiTrailing),
    TwistBeam(TwistBeam),
    FourLink(FourLink),
    PanhardAxle(PanhardAxle),
    TwinTrailingArm(TwinTrailingArm),
    SwingAxle(SwingAxle),
}

/// One axle's suspension: its kind and the alignment settings every kind has.
#[derive(Clone, Debug)]
pub struct Axle {
    pub suspension: Suspension,
    /// Static camber [deg] (negative: top of the wheel inwards) and toe-in per side [deg],
    /// set at the hub/upright (shims, track-rod length).
    pub static_camber_deg: f64,
    pub static_toe_in_deg: f64,
    /// Caster adjustment [deg] added to the base geometry (double wishbone: the upper ball
    /// joint moved fore/aft by wishbone shims; a steered rigid axle: the pins tilted in it);
    /// positive = more caster. Kinds without a
    /// steering axis ignore it.
    pub caster_adjust_deg: f64,
}

impl LeafAxle {
    fn node_names(&self) -> Vec<(&'static str, &str)> {
        vec![
            ("eye_node", self.eye_node.as_str()),
            ("shackle_node", self.shackle_node.as_str()),
            ("windup_node", self.windup_node.as_str()),
            ("damper_node", self.damper_node.as_str()),
        ]
    }
}

impl Suspension {
    /// Whether the wheels stand on the axle's own springs (`CoilOver::rate`), not on leaves or bars of the kind.
    pub(crate) fn on_the_axles_springs(&self) -> bool {
        use Suspension::*;
        !matches!(self, LeafAxle(_) | SteeredLeafAxle(_) | TransverseLeaf(_) | TwinTrailingArm(_) | SwingAxle(_))
    }

    /// Frame nodes (full names) that react the anti-roll bar's moment, if the kind has a
    /// bar (double wishbone and strut: at the lower arm pivots, where the bar's mounts
    /// are).
    pub(crate) fn anti_roll_nodes(&self) -> Option<Vec<String>> {
        let lower = |f: &str, r: &str| {
            Some(vec![side_name(f, true), side_name(f, false), side_name(r, true), side_name(r, false)])
        };
        match self {
            Suspension::DoubleWishbone(fc) => lower(&fc.lower_front_node, &fc.lower_rear_node),
            Suspension::MacPherson(fc) => lower(&fc.lower_front_node, &fc.lower_rear_node),
            // The leaf's coupling is reacted at its two mounts; with the crossmember's
            // ends (`rail_node`) so that the set is not a line (the moment is a pair of
            // vertical forces, carried mostly by the mounts).
            Suspension::TransverseLeaf(tl) => Some(vec![
                side_name(&tl.clamp_node, true),
                side_name(&tl.clamp_node, false),
                side_name(&tl.rail_node, true),
                side_name(&tl.rail_node, false),
            ]),
            // The leaves' twist is reacted where they are held.
            Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(SteeredLeafAxle { axle: la, .. }) if la.leaf_twist != 0.0 => {
                lower(&la.eye_node, &la.shackle_node)
            }
            Suspension::DeDion(dd) => dd.bar_nodes.as_ref().and_then(|(mount, second)| lower(mount, second)),
            Suspension::SemiTrailing(st) => st.bar_nodes.as_ref().and_then(|(mount, second)| lower(mount, second)),
            // The twist beam's torsion is internal to the axle (see `crate::twist`).
            Suspension::LeafAxle(_) | Suspension::SteeredLeafAxle(_) | Suspension::TwistBeam(_) => None,
            // No rear bar on the four-link axle as built (a bar would need its own mounts).
            Suspension::FourLink(_) => None,
            // No bar on this axle as built.
            Suspension::PanhardAxle(_) => None,
            // A bar between the lower arms: reacted at the torsion tubes' ends.
            Suspension::TwinTrailingArm(tt) => Some(vec![
                side_name(&tt.lower_pivot_node, true),
                side_name(&tt.lower_pivot_node, false),
                side_name(&tt.upper_pivot_node, true),
                side_name(&tt.upper_pivot_node, false),
            ]),
            Suspension::SwingAxle(_) => None,
        }
    }

    /// The right-hand wheel's centre in the design [m].
    pub fn wheel_centre(&self) -> Vector3<f64> {
        match self {
            Suspension::DoubleWishbone(s) => s.wheel_centre,
            Suspension::DeDion(s) => s.wheel_centre,
            Suspension::MacPherson(s) => s.wheel_centre,
            Suspension::LeafAxle(s) => s.wheel_centre,
            Suspension::SteeredLeafAxle(s) => s.axle.wheel_centre,
            Suspension::TransverseLeaf(s) => s.wheel_centre,
            Suspension::SemiTrailing(s) => s.wheel_centre,
            Suspension::TwistBeam(s) => s.wheel_centre,
            Suspension::FourLink(s) => s.wheel_centre,
            Suspension::PanhardAxle(s) => s.wheel_centre,
            Suspension::TwinTrailingArm(s) => s.wheel_centre,
            Suspension::SwingAxle(s) => s.wheel_centre,
        }
    }

    /// The frame nodes it is fixed to: the field and the node's name.
    pub fn node_names(&self) -> Vec<(&'static str, &str)> {
        match self {
            Suspension::DoubleWishbone(s) => {
                let mut all = vec![("lower_front_node", s.lower_front_node.as_str()), ("lower_rear_node", s.lower_rear_node.as_str()), ("upper_front_node", s.upper_front_node.as_str()), ("upper_rear_node", s.upper_rear_node.as_str()), ("rack_node", s.rack_node.as_str()), ("coilover_node", s.coilover_node.as_str())];
                all.extend(s.coilover_second.as_deref().map(|n| ("coilover_second", n)));
                all.extend(s.damper.as_ref().map(|d| ("damper", d.node.as_str())));
                all
            }
            Suspension::DeDion(s) => {
                let mut all = vec![("a_frame_node", s.a_frame_node.as_str()), ("radius_arm_node", s.radius_arm_node.as_str()), ("coilover_node", s.coilover_node.as_str())];
                all.extend(s.bar_nodes.iter().flat_map(|(mount, second)| [("bar_nodes", mount.as_str()), ("bar_nodes", second.as_str())]));
                all
            }
            Suspension::MacPherson(s) => vec![("lower_front_node", s.lower_front_node.as_str()), ("lower_rear_node", s.lower_rear_node.as_str()), ("rack_node", s.rack_node.as_str()), ("top_node", s.top_node.as_str())],
            Suspension::LeafAxle(s) => s.node_names(),
            Suspension::SteeredLeafAxle(s) => {
                let mut all = s.axle.node_names();
                all.push(("box_node", s.knuckles.box_node.as_str()));
                all
            }
            Suspension::TransverseLeaf(s) => vec![("clamp_node", s.clamp_node.as_str()), ("rail_node", s.rail_node.as_str()), ("upper_front_node", s.upper_front_node.as_str()), ("upper_rear_node", s.upper_rear_node.as_str()), ("rack_node", s.rack_node.as_str()), ("damper_node", s.damper_node.as_str())],
            Suspension::SemiTrailing(s) => {
                let mut all = vec![("inner_node", s.inner_node.as_str()), ("outer_node", s.outer_node.as_str()), ("spring_node", s.spring_node.as_str()), ("damper_node", s.damper_node.as_str())];
                all.extend(s.bar_nodes.iter().flat_map(|(mount, second)| [("bar_nodes", mount.as_str()), ("bar_nodes", second.as_str())]));
                all
            }
            Suspension::TwistBeam(s) => vec![("bush_node", s.bush_node.as_str()), ("spring_node", s.spring_node.as_str()), ("damper_node", s.damper_node.as_str())],
            Suspension::FourLink(s) => vec![("lower_node", s.lower_node.as_str()), ("upper_node", s.upper_node.as_str()), ("spring_node", s.spring_node.as_str()), ("damper_node", s.damper_node.as_str())],
            Suspension::PanhardAxle(s) => vec![("arm_node", s.arm_node.as_str()), ("rod_node", s.rod_node.as_str()), ("panhard_node", s.panhard_node.as_str()), ("spring_node", s.spring_node.as_str()), ("damper_node", s.damper_node.as_str())],
            Suspension::TwinTrailingArm(s) => vec![("upper_pivot_node", s.upper_pivot_node.as_str()), ("lower_pivot_node", s.lower_pivot_node.as_str()), ("rack_node", s.rack_node.as_str()), ("damper_node", s.damper_node.as_str())],
            Suspension::SwingAxle(s) => vec![("inner_node", s.inner_node.as_str()), ("plate_node", s.plate_node.as_str()), ("damper_node", s.damper_node.as_str())],
        }
    }
}

impl Axle {
    pub fn double_wishbone(&self) -> Option<&DoubleWishbone> {
        match &self.suspension {
            Suspension::DoubleWishbone(d) => Some(d),
            _ => None,
        }
    }

    pub fn double_wishbone_mut(&mut self) -> Option<&mut DoubleWishbone> {
        match &mut self.suspension {
            Suspension::DoubleWishbone(d) => Some(d),
            _ => None,
        }
    }

    pub fn de_dion(&self) -> Option<&DeDion> {
        match &self.suspension {
            Suspension::DeDion(d) => Some(d),
            _ => None,
        }
    }

    pub fn de_dion_mut(&mut self) -> Option<&mut DeDion> {
        match &mut self.suspension {
            Suspension::DeDion(d) => Some(d),
            _ => None,
        }
    }

    pub fn macpherson(&self) -> Option<&MacPherson> {
        match &self.suspension {
            Suspension::MacPherson(d) => Some(d),
            _ => None,
        }
    }

    /// The rigid axle on leaf springs, steered or not.
    pub fn leaf_axle(&self) -> Option<&LeafAxle> {
        match &self.suspension {
            Suspension::LeafAxle(d) => Some(d),
            Suspension::SteeredLeafAxle(d) => Some(&d.axle),
            _ => None,
        }
    }

    /// The steering knuckles of a rigid axle that has them.
    pub fn knuckles(&self) -> Option<&Knuckles> {
        match &self.suspension {
            Suspension::SteeredLeafAxle(d) => Some(&d.knuckles),
            _ => None,
        }
    }

    pub fn transverse_leaf(&self) -> Option<&TransverseLeaf> {
        match &self.suspension {
            Suspension::TransverseLeaf(d) => Some(d),
            _ => None,
        }
    }

    pub fn semi_trailing(&self) -> Option<&SemiTrailing> {
        match &self.suspension {
            Suspension::SemiTrailing(d) => Some(d),
            _ => None,
        }
    }

    pub fn twist_beam(&self) -> Option<&TwistBeam> {
        match &self.suspension {
            Suspension::TwistBeam(d) => Some(d),
            _ => None,
        }
    }

    pub fn four_link(&self) -> Option<&FourLink> {
        match &self.suspension {
            Suspension::FourLink(d) => Some(d),
            _ => None,
        }
    }

    pub fn twin_trailing_arm(&self) -> Option<&TwinTrailingArm> {
        match &self.suspension {
            Suspension::TwinTrailingArm(d) => Some(d),
            _ => None,
        }
    }

    pub fn swing_axle(&self) -> Option<&SwingAxle> {
        match &self.suspension {
            Suspension::SwingAxle(d) => Some(d),
            _ => None,
        }
    }

    /// Ratio of reduction gears in the hubs, if the kind has them (wheel speed is the half
    /// shaft's over it). The half shaft then carries the wheel's torque over the ratio, in
    /// the opposite sense, and the gear case on the unsprung assembly reacts the rest: the
    /// wheel's torque times (1 + 1/ratio), against the wheel's sense.
    pub fn hub_reduction(&self) -> Option<f64> {
        match &self.suspension {
            Suspension::SwingAxle(d) => d.hub_ratio,
            _ => None,
        }
    }

    /// Unsprung mass of the whole axle [kg].
    pub fn unsprung_mass(&self) -> f64 {
        match &self.suspension {
            Suspension::DoubleWishbone(d) => 2.0 * d.mass,
            Suspension::DeDion(d) => d.mass,
            Suspension::MacPherson(d) => 2.0 * d.mass,
            Suspension::LeafAxle(d) => d.mass,
            Suspension::SteeredLeafAxle(d) => d.axle.mass,
            Suspension::TransverseLeaf(d) => 2.0 * d.mass,
            Suspension::SemiTrailing(d) => 2.0 * d.mass,
            Suspension::TwistBeam(d) => 2.0 * d.mass,
            Suspension::FourLink(d) => d.mass,
            Suspension::PanhardAxle(d) => d.mass,
            Suspension::TwinTrailingArm(d) => 2.0 * d.mass,
            Suspension::SwingAxle(d) => 2.0 * d.mass,
        }
    }
}

/// Vertical lever [m] that sets a leaf spring unit's force direction: the unit acts from
/// the seat to a point this far above the eye/shackle line, so its force is vertical in
/// chassis axes to within the frame's flex.
pub(crate) const LEAF_LEVER: f64 = 1.0;

/// Frame node name on one side ("_r" / "_l" suffix of a mirrored node pair).
pub(crate) fn side_name(base: &str, right: bool) -> String {
    format!("{base}_{}", if right { "r" } else { "l" })
}

/// A right-hand point, or its mirror image on the left.
pub(crate) fn mirror(v: Vector3<f64>, right: bool) -> Vector3<f64> {
    if right {
        v
    } else {
        Vector3::new(v.x, v.y, -v.z)
    }
}

/// Registers frame nodes as force pickups while the kinds are built. Pickup numbering
/// follows registration order, which the floating-point sums over pickups follow too.
pub(crate) struct Attach<'a> {
    pub frame: &'a FrameModel,
    pub flex: &'a mut FlexTable,
}

impl Attach<'_> {
    /// Pickup index and undeformed position of a frame node (full name).
    pub fn pickup(&mut self, name: &str) -> (usize, Vector3<f64>) {
        let n = self.frame.def.index(name);
        (self.flex.add(self.frame, n), self.frame.nodes[n].coords)
    }

    /// A pickup at the weighted mean of frame nodes (full names, weights summing to 1)
    /// and its undeformed position.
    pub fn blend(&mut self, nodes: &[(String, f64)]) -> (usize, Vector3<f64>) {
        let idx: Vec<(usize, f64)> = nodes.iter().map(|(n, w)| (self.frame.def.index(n), *w)).collect();
        let i = self.flex.add_blend(self.frame, &idx);
        (i, self.flex.r0[i])
    }
}

/// A strut's sliding friction as built: its two plane rows, its axis (design, chassis
/// axes) and the friction data.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrutBuilt {
    pub rows: [usize; 2],
    pub axis: Vector3<f64>,
    pub mu: f64,
    pub top_to_guide: f64,
    pub guide_to_piston: f64,
    pub v0: f64,
}

/// An assembly as a kind builds it.
pub(crate) struct BuiltAssembly {
    pub def: AssemblyDef,
    pub name: &'static str,
    /// Side of each coordinate's wheel (false left, true right).
    pub sides: [bool; MAX_COORDS],
    pub strut: Option<StrutBuilt>,
}

/// Force law of a spring/damper unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum UnitLaw {
    /// The axle's coil-over (spring, dampers and stops of `CarParams::coilover`).
    CoilOver,
    /// Damper only: the axle's `CoilOver` dampers and stops, its spring left out.
    Damper,
    /// Damping alone: the unit's stops are a unit of their own (`Stops`), on the axle's
    /// line.
    DamperBare,
    /// The axle's stops on the axle's own line, without damping: the `CoilOver`'s bump
    /// rubber (on the body over the axle, `bump_gap` of the unit's compression before it
    /// touches, then `bump_rate`) and droop stop (`droop_gap` of extension, `droop_rate`),
    /// both progressive.
    Stops,
    /// Leaf spring: linear rate at the seat with inter-leaf Coulomb friction (a fraction
    /// of the leaf's load, regularised over `v0`).
    Leaf { rate: f64, friction: f64, v0: f64 },
    /// Coil spring alone (the axle's `CoilOver` rate; it only pushes): damping and stops
    /// are in a separate damper unit.
    Spring,
    /// Torsion bar acting on an arm: `rate` [Nm/rad] on the angle of the line from the
    /// unit's frame node (the arm's pivot) to its point on the assembly, about `axis`
    /// (chassis axes, unit). Energy ½ rate (θ_free − θ)²; the force on the assembly is
    /// square to the arm in the plane across the axis, and the body takes the opposite
    /// force at the same point (the bar's torque at its anchor and the pivot's reaction
    /// together). Damping and stops are in a separate damper unit.
    Torsion { rate: f64, axis: Vector3<f64> },
}

/// A spring/damper unit: from `body` (design position on the assembly) to the body: frame
/// node `top`, or (with `second`) the point `(1 − w) top + w second + offset`, the
/// reaction shared between the two nodes in those proportions, `w` the lever ratio of
/// `body` between them along chassis X (a leaf between its eye and shackle, `offset` a
/// vertical lever arm that sets the force direction), or along chassis Z with `lever_z`
/// (a transverse leaf's eye outside its two mounts: `w` negative, the far mount pulled).
pub(crate) struct SpringMount {
    /// Index into the axle's assemblies.
    pub assembly: usize,
    pub right: bool,
    pub body: Vector3<f64>,
    pub top: String,
    pub second: Option<String>,
    pub offset: Vector3<f64>,
    pub lever_z: bool,
    pub law: UnitLaw,
}

fn corner_name(front: bool, right: bool) -> &'static str {
    match (front, right) {
        (true, false) => "front left",
        (true, true) => "front right",
        (false, false) => "rear left",
        (false, true) => "rear right",
    }
}

impl Axle {
    /// The axle's unsprung assemblies, left before right.
    pub(crate) fn build_assemblies(&self, front: bool, at: &mut Attach) -> Vec<BuiltAssembly> {
        match &self.suspension {
            Suspension::DoubleWishbone(fc) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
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
                        (rk.0, rk.1, mirror(fc.tie_rod_inner_offset, right), front),
                    ];
                    let lbj = mirror(fc.lower_ball_joint, right);
                    let ubj = mirror(self.upper_ball_joint(fc), right);
                    let tro = mirror(fc.tie_rod_outer, right);
                    let body = [lbj, lbj, ubj, ubj, tro];
                    let wc = mirror(fc.wheel_centre, right);
                    let def = build_assembly(&pickups, &body, &[wc], mirror(fc.cg, right), fc.mass, Matrix3::from_diagonal(&fc.inertia));
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right], strut: None });
                }
                out
            }
            Suspension::DeDion(rr) => {
                let ab_l = at.pickup(&side_name(&rr.a_frame_node, false));
                let ab_r = at.pickup(&side_name(&rr.a_frame_node, true));
                let ra_l = at.pickup(&side_name(&rr.radius_arm_node, false));
                let ra_r = at.pickup(&side_name(&rr.radius_arm_node, true));
                let z = Vector3::zeros();
                let pickups = [(ab_l.0, ab_l.1, z, false), (ab_r.0, ab_r.1, z, false), (ra_l.0, ra_l.1, z, false), (ra_r.0, ra_r.1, z, false)];
                let body = [rr.a_frame_apex, rr.a_frame_apex, mirror(rr.radius_arm_body, false), mirror(rr.radius_arm_body, true)];
                let def = build_assembly(
                    &pickups,
                    &body,
                    &[mirror(rr.wheel_centre, false), mirror(rr.wheel_centre, true)],
                    rr.cg,
                    rr.mass,
                    Matrix3::from_diagonal(&rr.inertia),
                );
                vec![BuiltAssembly { def, name: if front { "front" } else { "rear" }, sides: [false, true], strut: None }]
            }
            Suspension::MacPherson(fc) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
                    let lf = pk(&fc.lower_front_node);
                    let lr = pk(&fc.lower_rear_node);
                    let rk = pk(&fc.rack_node);
                    let tp = pk(&fc.top_node);
                    let z = Vector3::zeros();
                    let pickups = [
                        (lf.0, lf.1, z, false),
                        (lr.0, lr.1, z, false),
                        (rk.0, rk.1, mirror(fc.tie_rod_inner_offset, right), front),
                        (tp.0, tp.1, z, false),
                        (tp.0, tp.1, z, false),
                    ];
                    let lbj = mirror(fc.lower_ball_joint, right);
                    let tro = mirror(fc.tie_rod_outer, right);
                    let top = tp.1;
                    let body = [lbj, lbj, tro, top, top];
                    let wc = mirror(fc.wheel_centre, right);
                    let mut def = build_assembly(&pickups, &body, &[wc], mirror(fc.cg, right), fc.mass, Matrix3::from_diagonal(&fc.inertia));
                    let axis = (top - mirror(fc.strut_lower, right)).normalize();
                    let n1 = axis.cross(&Vector3::x()).normalize();
                    let n2 = axis.cross(&n1);
                    def.set_plane_row(3, top, n1);
                    def.set_plane_row(4, top, n2);
                    let f = &fc.friction;
                    let strut = StrutBuilt {
                        rows: [3, 4],
                        axis,
                        mu: f.mu,
                        top_to_guide: f.top_to_guide,
                        guide_to_piston: f.guide_to_piston,
                        v0: f.v0,
                    };
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right], strut: Some(strut) });
                }
                out
            }
            Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(SteeredLeafAxle { axle: la, .. }) => {
                let eye = [false, true].map(|r| at.pickup(&side_name(&la.eye_node, r)));
                let wu = at.pickup(&la.windup_node);
                // Link of each leaf's fixed half: from 1/4 of the way from the eye to the seat.
                let pivot = |r: bool| {
                    let s = mirror(la.seat, r);
                    s + (eye[r as usize].1 - s) * 0.75
                };
                let (pl, pr) = (pivot(false), pivot(true));
                let drop = Vector3::new(0.0, -la.windup_drop, 0.0);
                let wu_end = Vector3::new(0.5 * (pl.x + pr.x), 0.5 * (pl.y + pr.y), 0.0) + drop;
                let wu_body = Vector3::new(la.seat.x, la.seat.y, 0.0) + drop;
                // Lateral row at the axle: each leaf takes the side load at its seat to
                // its fixed eye and its shackle (whose pin bushes hold it sideways) in
                // inverse proportion to their distance from the seat, half to each leaf.
                // The row's chassis point moves with that weighted mean of the four
                // hangers.
                let shackle_x = at.frame.nodes[at.frame.def.index(&side_name(&la.shackle_node, true))].x;
                let w = (eye[1].1.x - la.seat.x) / (eye[1].1.x - shackle_x);
                let hangers: Vec<(String, f64)> = [false, true]
                    .into_iter()
                    .flat_map(|r| [(side_name(&la.eye_node, r), 0.5 * (1.0 - w)), (side_name(&la.shackle_node, r), 0.5 * w)])
                    .collect();
                let mid = at.blend(&hangers);
                let lat = Vector3::new(la.seat.x, mid.1.y, 0.0);
                let pickups = [
                    (eye[0].0, eye[0].1, pl - eye[0].1, false),
                    (eye[1].0, eye[1].1, pr - eye[1].1, false),
                    (wu.0, wu.1, wu_end - wu.1, false),
                    (mid.0, mid.1, lat - mid.1, false),
                ];
                let body = [mirror(la.seat, false), la.seat, wu_body, lat];
                let mut def = build_assembly(
                    &pickups,
                    &body,
                    &[mirror(la.wheel_centre, false), la.wheel_centre],
                    la.cg,
                    la.mass,
                    Matrix3::from_diagonal(&la.inertia),
                );
                def.set_plane_row(3, lat, Vector3::z());
                vec![BuiltAssembly { def, name: if front { "front" } else { "rear" }, sides: [false, true], strut: None }]
            }
            Suspension::TransverseLeaf(tl) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
                    let cl = pk(&tl.clamp_node);
                    let uf = pk(&tl.upper_front_node);
                    let ur = pk(&tl.upper_rear_node);
                    let rk = pk(&tl.rack_node);
                    let eye = mirror(tl.lower_joint, right);
                    // Equivalent pivot of this half of the leaf, on the line from its mount
                    // to its eye; the two links leave it ahead of and behind it.
                    let pivot = cl.1 + (eye - cl.1) * tl.pivot_fraction;
                    let spread = Vector3::new(tl.link_spread, 0.0, 0.0);
                    let z = Vector3::zeros();
                    let pickups = [
                        (cl.0, cl.1, pivot + spread - cl.1, false),
                        (cl.0, cl.1, pivot - spread - cl.1, false),
                        (uf.0, uf.1, z, false),
                        (ur.0, ur.1, z, false),
                        (rk.0, rk.1, mirror(tl.tie_rod_inner_offset, right), front),
                    ];
                    let mut ubj_d = tl.upper_ball_joint;
                    ubj_d.x -= (ubj_d.y - tl.lower_joint.y) * self.caster_adjust_deg.to_radians().tan();
                    let ubj = mirror(ubj_d, right);
                    let tro = mirror(tl.tie_rod_outer, right);
                    let body = [eye, eye, ubj, ubj, tro];
                    let wc = mirror(tl.wheel_centre, right);
                    let def = build_assembly(&pickups, &body, &[wc], mirror(tl.cg, right), tl.mass, Matrix3::from_diagonal(&tl.inertia));
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right], strut: None });
                }
                out
            }
            Suspension::SemiTrailing(st) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
                    let pi = pk(&st.inner_node);
                    let po = pk(&st.outer_node);
                    let z = Vector3::zeros();
                    let pickups = [
                        (pi.0, pi.1, z, false),
                        (pi.0, pi.1, z, false),
                        (pi.0, pi.1, z, false),
                        (po.0, po.1, z, false),
                        (po.0, po.1, z, false),
                    ];
                    let body = [pi.1, pi.1, pi.1, po.1, po.1];
                    let wc = mirror(st.wheel_centre, right);
                    let mut def = build_assembly(&pickups, &body, &[wc], mirror(st.cg, right), st.mass, Matrix3::from_diagonal(&st.inertia));
                    // Inner pivot: a spherical joint (three plane rows through it); outer
                    // pivot held on the axis (two rows with normals across it).
                    def.set_plane_row(0, pi.1, Vector3::x());
                    def.set_plane_row(1, pi.1, Vector3::y());
                    def.set_plane_row(2, pi.1, Vector3::z());
                    let axis = (po.1 - pi.1).normalize();
                    let n1 = axis.cross(&Vector3::y()).normalize();
                    let n2 = axis.cross(&n1);
                    def.set_plane_row(3, po.1, n1);
                    def.set_plane_row(4, po.1, n2);
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right], strut: None });
                }
                out
            }
            Suspension::TwistBeam(tb) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let (pk, bush) = at.pickup(&side_name(&tb.bush_node, right));
                    let cg = mirror(tb.cg, right);
                    let row = |n: Vector3<f64>| LinkDef {
                        pickup: pk,
                        offset: Vector3::zeros(),
                        rack: false,
                        body: bush - cg,
                        length: 0.0,
                        line: Some(LineRow { point: bush - cg, normal: n }),
                    };
                    let mut links = [row(Vector3::x()); MAX_LINKS];
                    links[1] = row(Vector3::y());
                    links[2] = row(Vector3::z());
                    let wc = mirror(tb.wheel_centre, right);
                    let mut wheel = [Vector3::zeros(); MAX_COORDS];
                    let mut wheel_y0 = [0.0; MAX_COORDS];
                    wheel[0] = wc - cg;
                    wheel_y0[0] = wc.y;
                    // Three plane rows (the bush) and one coordinate: the rest of the
                    // half's location is its coupling to the other half (`crate::twist`).
                    let def = AssemblyDef {
                        n_links: 3,
                        links,
                        n_coords: 1,
                        wheel,
                        wheel_y0,
                        cg0: cg,
                        mass: tb.mass,
                        inertia: Matrix3::from_diagonal(&tb.inertia),
                    };
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right], strut: None });
                }
                out
            }
            Suspension::FourLink(fl) => {
                let lo = [false, true].map(|r| at.pickup(&side_name(&fl.lower_node, r)));
                let up = [false, true].map(|r| at.pickup(&side_name(&fl.upper_node, r)));
                let z = Vector3::zeros();
                let pickups = [
                    (lo[0].0, lo[0].1, z, false),
                    (lo[1].0, lo[1].1, z, false),
                    (up[0].0, up[0].1, z, false),
                    (up[1].0, up[1].1, z, false),
                ];
                let body = [
                    mirror(fl.lower_axle, false),
                    fl.lower_axle,
                    mirror(fl.upper_axle, false),
                    fl.upper_axle,
                ];
                let def = build_assembly(
                    &pickups,
                    &body,
                    &[mirror(fl.wheel_centre, false), fl.wheel_centre],
                    fl.cg,
                    fl.mass,
                    Matrix3::from_diagonal(&fl.inertia),
                );
                vec![BuiltAssembly {
                    def,
                    name: if front { "front" } else { "rear" },
                    sides: [false, true],
                    strut: None,
                }]
            }
            Suspension::PanhardAxle(pa) => {
                let arm = [false, true].map(|r| at.pickup(&side_name(&pa.arm_node, r)));
                let rod = at.blend(&[false, true].map(|r| (side_name(&pa.rod_node, r), 0.5)));
                let across = at.pickup(&pa.panhard_node);
                let z = Vector3::zeros();
                let pickups = [
                    (arm[0].0, arm[0].1, z, false),
                    (arm[1].0, arm[1].1, z, false),
                    (rod.0, rod.1, z, false),
                    (across.0, across.1, z, false),
                ];
                let body = [
                    mirror(pa.arm_axle, false),
                    pa.arm_axle,
                    Vector3::new(pa.rod_axle.x, pa.rod_axle.y, 0.0),
                    pa.panhard_axle,
                ];
                let def = build_assembly(
                    &pickups,
                    &body,
                    &[mirror(pa.wheel_centre, false), pa.wheel_centre],
                    pa.cg,
                    pa.mass,
                    Matrix3::from_diagonal(&pa.inertia),
                );
                vec![BuiltAssembly { def, name: if front { "front" } else { "rear" }, sides: [false, true], strut: None }]
            }
            Suspension::TwinTrailingArm(tt) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
                    let up = pk(&tt.upper_pivot_node);
                    let lo = pk(&tt.lower_pivot_node);
                    let rk = pk(&tt.rack_node);
                    let uj = mirror(tt.upper_joint, right);
                    let lj = mirror(tt.lower_joint, right);
                    // Each arm's end held from two points on its axis: the point level with
                    // the joint across the car (a link along the arm) and one `axis_span`
                    // inward of the pivot (a link reaching out to the joint).
                    let on_axis =
                        |p: Vector3<f64>, j: Vector3<f64>| Vector3::new(0.0, 0.0, j.z - p.z);
                    let inward = mirror(Vector3::new(0.0, 0.0, -tt.axis_span), right);
                    let pickups = [
                        (up.0, up.1, on_axis(up.1, uj), false),
                        (up.0, up.1, inward, false),
                        (lo.0, lo.1, on_axis(lo.1, lj), false),
                        (lo.0, lo.1, inward, false),
                        (rk.0, rk.1, mirror(tt.tie_rod_inner_offset, right), front),
                    ];
                    let tro = mirror(tt.tie_rod_outer, right);
                    let body = [uj, uj, lj, lj, tro];
                    let wc = mirror(tt.wheel_centre, right);
                    let def = build_assembly(
                        &pickups,
                        &body,
                        &[wc],
                        mirror(tt.cg, right),
                        tt.mass,
                        Matrix3::from_diagonal(&tt.inertia),
                    );
                    out.push(BuiltAssembly {
                        def,
                        name: corner_name(front, right),
                        sides: [right, right],
                        strut: None,
                    });
                }
                out
            }
            Suspension::SwingAxle(sa) => {
                let mut out = Vec::new();
                for right in [false, true] {
                    let mut pk = |base: &str| at.pickup(&side_name(base, right));
                    let pi = pk(&sa.inner_node);
                    let pr = pk(&sa.plate_node);
                    let z = Vector3::zeros();
                    let pickups = [
                        (pi.0, pi.1, z, false),
                        (pi.0, pi.1, z, false),
                        (pi.0, pi.1, z, false),
                        (pr.0, pr.1, z, false),
                        (pr.0, pr.1, z, false),
                    ];
                    let body = [pi.1, pi.1, pi.1, pr.1, pr.1];
                    let wc = mirror(sa.wheel_centre, right);
                    let mut def = build_assembly(
                        &pickups,
                        &body,
                        &[wc],
                        mirror(sa.cg, right),
                        sa.mass,
                        Matrix3::from_diagonal(&sa.inertia),
                    );
                    // Tube's inner joint: spherical (three plane rows through it). Plate
                    // root: held along X and Y, free across the plate (along Z).
                    def.set_plane_row(0, pi.1, Vector3::x());
                    def.set_plane_row(1, pi.1, Vector3::y());
                    def.set_plane_row(2, pi.1, Vector3::z());
                    def.set_plane_row(3, pr.1, Vector3::x());
                    def.set_plane_row(4, pr.1, Vector3::y());
                    out.push(BuiltAssembly {
                        def,
                        name: corner_name(front, right),
                        sides: [right, right],
                        strut: None,
                    });
                }
                out
            }
        }
    }

    /// The steering knuckles, if the kind has them, on the axle's assembly `asm` as built. The
    /// box's node is a pickup of its own: call it after `build_assemblies`.
    pub(crate) fn build_knuckles(&self, front: bool, asm: usize, def: &AssemblyDef, at: &mut Attach) -> Option<KnucklePair> {
        let Suspension::SteeredLeafAxle(s) = &self.suspension else { return None };
        let node = at.pickup(&s.knuckles.box_node);
        Some(KnucklePair::new(&s.knuckles, asm, def.cg0, s.axle.wheel_centre, node, self.caster_adjust_deg.to_radians(), front))
    }

    /// A right-hand double wishbone's upper ball joint where the castor setting has it.
    fn upper_ball_joint(&self, fc: &DoubleWishbone) -> Vector3<f64> {
        let mut joint = fc.upper_ball_joint;
        joint.x -= (joint.y - fc.lower_ball_joint.y) * self.caster_adjust_deg.to_radians().tan();
        joint
    }

    /// The spring/damper units: the load-carrying unit of each wheel (left then right),
    /// then any separate dampers.
    pub(crate) fn spring_mounts(&self) -> Vec<SpringMount> {
        let coil = |assembly: usize, right: bool, body: Vector3<f64>, top: String| SpringMount {
            assembly,
            right,
            body,
            top,
            second: None,
            offset: Vector3::zeros(),
            lever_z: false,
            law: UnitLaw::CoilOver,
        };
        match &self.suspension {
            Suspension::DoubleWishbone(fc) => {
                let foot = match fc.spring_at {
                    Joint::Lower => fc.lower_ball_joint,
                    Joint::Upper => self.upper_ball_joint(fc),
                };
                let spring = |right: bool| {
                    let mut m = coil(right as usize, right, mirror(foot, right), side_name(&fc.coilover_node, right));
                    if let Some(n) = &fc.coilover_second {
                        m.second = Some(side_name(n, right));
                        m.lever_z = true;
                    }
                    if fc.damper.is_some() {
                        m.law = UnitLaw::Spring;
                    }
                    m
                };
                let damper = |d: &SeparateDamper, right: bool| {
                    let mut m = coil(right as usize, right, mirror(d.body, right), side_name(&d.node, right));
                    m.law = UnitLaw::Damper;
                    m
                };
                let mut v: Vec<SpringMount> = [false, true].map(spring).into();
                v.extend(fc.damper.iter().flat_map(|d| [false, true].map(|right| damper(d, right))));
                v
            }
            Suspension::DeDion(rr) => {
                [false, true].map(|right| coil(0, right, mirror(rr.coilover_body, right), side_name(&rr.coilover_node, right))).into()
            }
            Suspension::MacPherson(fc) => {
                [false, true].map(|right| coil(right as usize, right, mirror(fc.spring_seat, right), side_name(&fc.top_node, right))).into()
            }
            Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(SteeredLeafAxle { axle: la, .. }) => {
                let law = UnitLaw::Leaf { rate: la.leaf_rate, friction: la.interleaf_friction, v0: la.friction_v0 };
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    v.push(SpringMount {
                        assembly: 0,
                        right,
                        body: mirror(la.seat, right),
                        top: side_name(&la.eye_node, right),
                        second: Some(side_name(&la.shackle_node, right)),
                        offset: Vector3::new(0.0, LEAF_LEVER, 0.0),
                        lever_z: false,
                        law,
                    });
                }
                for right in [false, true] {
                    let mut d = coil(0, right, mirror(la.damper_body, right), side_name(&la.damper_node, right));
                    d.law = UnitLaw::DamperBare;
                    v.push(d);
                }
                // The stops, on the leaf's own line over each seat: the bump rubber on the
                // frame rail, met by the axle (its seat and clamp plate), and the droop
                // limit (the dampers' full extension, which the real dampers' length
                // follows nearly one to one with the wheel). Not on the model's dampers: the
                // leaf's kinematic stand-in swings the axle forward as it rises or drops
                // far, so a damper's length changes far less than the wheel's travel (75 mm
                // for 0.33 m of bump with one wheel up) and stops there let the axle reach
                // the leaf's kinematic limit in a hard landing or with a wheel pulled out.
                for right in [false, true] {
                    v.push(SpringMount {
                        assembly: 0,
                        right,
                        body: mirror(la.seat, right),
                        top: side_name(&la.eye_node, right),
                        second: Some(side_name(&la.shackle_node, right)),
                        offset: Vector3::new(0.0, LEAF_LEVER, 0.0),
                        lever_z: false,
                        law: UnitLaw::Stops,
                    });
                }
                v
            }
            Suspension::TransverseLeaf(tl) => {
                let law = UnitLaw::Leaf { rate: tl.leaf_rate, friction: tl.interleaf_friction, v0: tl.friction_v0 };
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    // The eye's heave unit, reacted at the near mount and (pulled the other
                    // way) at the far one: a beam overhanging its two supports.
                    v.push(SpringMount {
                        assembly: right as usize,
                        right,
                        body: mirror(tl.lower_joint, right),
                        top: side_name(&tl.clamp_node, right),
                        second: Some(side_name(&tl.clamp_node, !right)),
                        offset: Vector3::new(0.0, LEAF_LEVER, 0.0),
                        lever_z: true,
                        law,
                    });
                }
                for right in [false, true] {
                    let mut d = coil(right as usize, right, mirror(tl.damper_body, right), side_name(&tl.damper_node, right));
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
            Suspension::TwistBeam(st) => {
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    let mut s = coil(right as usize, right, mirror(st.spring_body, right), side_name(&st.spring_node, right));
                    s.law = UnitLaw::Spring;
                    v.push(s);
                }
                for right in [false, true] {
                    let mut d = coil(right as usize, right, mirror(st.damper_body, right), side_name(&st.damper_node, right));
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
            Suspension::SemiTrailing(st) => {
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    let mut s = coil(right as usize, right, mirror(st.spring_body, right), side_name(&st.spring_node, right));
                    s.law = UnitLaw::Spring;
                    v.push(s);
                }
                for right in [false, true] {
                    let mut d = coil(right as usize, right, mirror(st.damper_body, right), side_name(&st.damper_node, right));
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
            Suspension::FourLink(fl) => {
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    // The spring on the lower arm, as a unit at the arm's axle end shared
                    // between the spring's top and the arm's pivot (see `FourLink`).
                    v.push(SpringMount {
                        assembly: 0,
                        right,
                        body: mirror(fl.lower_axle, right),
                        top: side_name(&fl.spring_node, right),
                        second: Some(side_name(&fl.lower_node, right)),
                        offset: Vector3::zeros(),
                        lever_z: false,
                        law: UnitLaw::Spring,
                    });
                }
                for right in [false, true] {
                    let mut d = coil(
                        0,
                        right,
                        mirror(fl.damper_body, right),
                        side_name(&fl.damper_node, right),
                    );
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
            Suspension::PanhardAxle(pa) => {
                // Both on the trailing arm, as units at its axle end shared between their own
                // top and the arm's pivot (see `PanhardAxle`).
                let on_arm = |right: bool, top: &str, law: UnitLaw| SpringMount {
                    assembly: 0,
                    right,
                    body: mirror(pa.arm_axle, right),
                    top: side_name(top, right),
                    second: Some(side_name(&pa.arm_node, right)),
                    offset: Vector3::zeros(),
                    lever_z: false,
                    law,
                };
                let units = [(&pa.spring_node, UnitLaw::Spring), (&pa.damper_node, UnitLaw::Damper)];
                units.iter().flat_map(|(top, law)| [false, true].map(|right| on_arm(right, top, *law))).collect()
            }
            Suspension::TwinTrailingArm(tt) => {
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    let mut s = coil(
                        right as usize,
                        right,
                        mirror(tt.lower_joint, right),
                        side_name(&tt.lower_pivot_node, right),
                    );
                    s.law = UnitLaw::Torsion {
                        rate: tt.torsion_rate,
                        axis: Vector3::z(),
                    };
                    v.push(s);
                }
                for right in [false, true] {
                    let mut d = coil(
                        right as usize,
                        right,
                        mirror(tt.damper_body, right),
                        side_name(&tt.damper_node, right),
                    );
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
            Suspension::SwingAxle(sa) => {
                let mut v: Vec<SpringMount> = Vec::new();
                for right in [false, true] {
                    let mut s = coil(
                        right as usize,
                        right,
                        mirror(sa.plate_end, right),
                        side_name(&sa.plate_node, right),
                    );
                    s.law = UnitLaw::Torsion {
                        rate: sa.torsion_rate,
                        axis: Vector3::z(),
                    };
                    v.push(s);
                }
                for right in [false, true] {
                    let mut d = coil(
                        right as usize,
                        right,
                        mirror(sa.damper_body, right),
                        side_name(&sa.damper_node, right),
                    );
                    d.law = UnitLaw::Damper;
                    v.push(d);
                }
                v
            }
        }
    }

    /// An anti-roll coupling the kind has of its own (a transverse leaf on two mounts, or the
    /// twist of longitudinal leaves, as a pair of forces at their seats): the
    /// points on the left and right assemblies whose vertical travel difference it acts on
    /// (design positions, chassis frame) and its rate [N/m]. None: the axle's bar, if any,
    /// acts on the wheel centres at `CarParams::arb`.
    pub(crate) fn own_anti_roll(&self) -> Option<([Vector3<f64>; 2], f64)> {
        match &self.suspension {
            Suspension::TransverseLeaf(tl) => Some(([mirror(tl.lower_joint, false), tl.lower_joint], tl.leaf_coupling)),
            Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(SteeredLeafAxle { axle: la, .. }) if la.leaf_twist != 0.0 => {
                Some(([mirror(la.seat, false), la.seat], la.leaf_twist / (2.0 * la.seat.z).powi(2)))
            }
            _ => None,
        }
    }
}
