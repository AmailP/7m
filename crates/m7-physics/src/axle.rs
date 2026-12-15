//! Suspension kinds. Each kind turns its geometry into what the car model is built from:
//! rigid unsprung assemblies located by pin-ended links ([`AssemblyDef`], solved by the
//! generic linkage solver in [`crate::suspension`]), the spring/damper units (one per
//! wheel, between a point on an assembly and a frame node), and the frame nodes that
//! react an anti-roll bar, if the kind has one. The car model only sees those, so a new
//! kind plugs in here without touching the stepping code.
//!
//! Wheels and coordinates: every wheel has one generalised coordinate, the chassis-Y
//! travel of its centre. An independent kind gives one assembly per wheel (one
//! coordinate each); a beam axle gives one assembly carrying both wheels (two
//! coordinates, heave and roll), so `links + coordinates = 6` per assembly.
//!
//! Kinds to come, and where they plug in:
//! * MacPherson strut: one assembly per wheel (upright + strut tube), lower arm (2
//!   links), tie rod (1 link) and the strut top held on the strut axis (2 rows), 1
//!   coordinate. Needs one new constraint kind in [`crate::suspension`]: a point held on
//!   a line (2 rows per constraint instead of 1 per link: residual, Jacobian rows in
//!   `AssemblyDef::rows`/`kinematics`, the velocity-product bias in
//!   `assembly_dynamics`). Each row is still a unit force direction acting at a frame
//!   pickup, so the car's force distribution needs no change.
//! * Rigid driven axle on leaf springs or links: like [`DeDion`] (one assembly, two
//!   coordinates), with the final drive in the axle: [`crate::driveline::DiffMount::Axle`]
//!   puts the drive reaction on the assembly. A leaf spring is located here as links
//!   (front eye, shackle, a lateral row) plus its spring unit.
//! * Trailing / semi-trailing arms: one assembly per wheel, the arm's pivot axis as two
//!   links from its two pivots plus enough links to fix the remaining freedoms, 1
//!   coordinate.
//! * Transverse leaf: as the kind above with the leaf as the upper (or lower) link and
//!   spring unit.

use crate::chassis::FlexTable;
use crate::frame::FrameModel;
use crate::suspension::{build_assembly, AssemblyDef, MAX_COORDS};
use nalgebra::{Matrix3, Vector3};

/// Double-wishbone corner (right-hand side given; the left is the mirror image).
#[derive(Clone, Debug)]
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
    /// Coil-over: frame node at the top; the bottom is on the lower ball joint.
    pub coilover_node: String,
    /// Unsprung assembly (upright, hub, brake, wheel, tyre, share of links).
    pub mass: f64,
    pub cg: Vector3<f64>,
    /// Principal inertia about the CG (non-spinning parts), chassis axes [kg m²].
    pub inertia: Vector3<f64>,
}

/// de Dion axle: a tube joining the two hub carriers, the final drive on the body (right-
/// hand points given; mirrored where paired).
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
}

/// The kinds of suspension an axle can have.
#[derive(Clone, Debug)]
pub enum Suspension {
    DoubleWishbone(DoubleWishbone),
    DeDion(DeDion),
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
    /// joint moved fore/aft by wishbone shims); positive = more caster. Kinds without a
    /// steering axis ignore it.
    pub caster_adjust_deg: f64,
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

    /// Unsprung mass of the whole axle [kg].
    pub fn unsprung_mass(&self) -> f64 {
        match &self.suspension {
            Suspension::DoubleWishbone(d) => 2.0 * d.mass,
            Suspension::DeDion(d) => d.mass,
        }
    }
}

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
}

/// An assembly as a kind builds it.
pub(crate) struct BuiltAssembly {
    pub def: AssemblyDef,
    pub name: &'static str,
    /// Side of each coordinate's wheel (false left, true right).
    pub sides: [bool; MAX_COORDS],
}

/// A spring/damper unit: from `body` (design position on the assembly) to frame node `top`.
pub(crate) struct SpringMount {
    /// Index into the axle's assemblies.
    pub assembly: usize,
    pub right: bool,
    pub body: Vector3<f64>,
    pub top: String,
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
                    let mut ubj_d = fc.upper_ball_joint;
                    ubj_d.x -= (ubj_d.y - fc.lower_ball_joint.y) * self.caster_adjust_deg.to_radians().tan();
                    let ubj = mirror(ubj_d, right);
                    let tro = mirror(fc.tie_rod_outer, right);
                    let body = [lbj, lbj, ubj, ubj, tro];
                    let wc = mirror(fc.wheel_centre, right);
                    let def = build_assembly(&pickups, &body, &[wc], mirror(fc.cg, right), fc.mass, Matrix3::from_diagonal(&fc.inertia));
                    out.push(BuiltAssembly { def, name: corner_name(front, right), sides: [right, right] });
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
                vec![BuiltAssembly { def, name: if front { "front" } else { "rear" }, sides: [false, true] }]
            }
        }
    }

    /// The spring/damper units, left then right.
    pub(crate) fn spring_mounts(&self) -> [SpringMount; 2] {
        match &self.suspension {
            Suspension::DoubleWishbone(fc) => [false, true].map(|right| SpringMount {
                assembly: right as usize,
                right,
                body: mirror(fc.lower_ball_joint, right),
                top: side_name(&fc.coilover_node, right),
            }),
            Suspension::DeDion(rr) => [false, true].map(|right| SpringMount {
                assembly: 0,
                right,
                body: mirror(rr.coilover_body, right),
                top: side_name(&rr.coilover_node, right),
            }),
        }
    }

    /// Frame nodes (full names) that react the anti-roll bar's moment, if the kind has a
    /// bar (double wishbone: at the lower wishbone pivots).
    pub(crate) fn anti_roll_nodes(&self) -> Option<Vec<String>> {
        match &self.suspension {
            Suspension::DoubleWishbone(fc) => Some(vec![
                side_name(&fc.lower_front_node, true),
                side_name(&fc.lower_front_node, false),
                side_name(&fc.lower_rear_node, true),
                side_name(&fc.lower_rear_node, false),
            ]),
            Suspension::DeDion(_) => None,
        }
    }
}
