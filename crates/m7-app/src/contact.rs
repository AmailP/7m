//! Contact between the car and the static world (guard rails, barriers, walls,
//! buildings, poles, parked cars): the car's structure crushes (elastic-plastic, per car
//! piece face) and guard rails deflect (elastic-plastic, per rail node), so an impact
//! follows force plateaus of real structures instead of a rigid penalty spring; see
//! `resolve` and docs/design.md. Forces go into the physics through
//! `Car::add_external_force`, recomputed before every 1 ms physics call.
//!
//! Geometry is in world coordinates whatever the car's attitude: each car piece is a box
//! in the chassis frame, an obstacle a vertical prism (a thick line, a post or a box)
//! between two heights. The part of a piece's box inside the obstacle's height range is
//! projected on the ground plane and tested there, so the contact normal is horizontal
//! (the obstacle's face) and the force acts at the height where the two overlap. A piece
//! whose box centre is above the top of a line obstacle (a car dropped or rolled onto a
//! rail, a barrier or a wall) bears on its top edges instead, with the face that looked
//! down when the contact started, along that face's normal. Each face's normal force
//! gives back no more work than it took in (see `resolve`). The physics owns the ground.

use crate::changes::{At, Changes, Id, RailId, What};
use crate::layout::{Layout, Obstacle, ObstacleGrid, ObstacleKind, Shape};
use crate::pushed::Others;
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::Car;

/// A car's contact outline, in the chassis frame [m]: five boxes, the body, then the wheel
/// corners FL, FR, RL, RR. It is measured from the car's model file (`model_outline`) and kept
/// with the drawn car (`cars::CarKind::shape_on`). Every car has the same five pieces, so the
/// crush memory and the plateaus (`car_plateau`) are shared. The world contacts meet the body
/// as two boxes where it is cut (`cut`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarShape {
    /// Each box from above, `(x0, x1, z0, z1, front)`. `front` is the front lower edge
    /// (height), drawn at the nose: the lower edge of the part of the box ahead of the front
    /// wheels' front, where a cone met nose-on touches (`cones`, which alone read it); the rest
    /// of the box reaches down to its lower edge in `piece_y`, as for the world contacts, which
    /// use the vertical extents only. On a wheel corner it is its own lower edge.
    pub pieces: [(f64, f64, f64, f64, f64); 5],
    /// Each box's lower and upper edge. 0 is the ground under the tyres that the car's file is
    /// drawn with. A larger tyre lifts the car, and this frame with it, so its corner reaches
    /// below 0, down to the ground that it stands on.
    pub piece_y: [(f64, f64); 5],
    /// How far the farthest corner of the boxes is from the chassis' origin [m]: whatever way
    /// the car lies, nothing of it is farther out (`new`).
    pub reach: f64,
    /// Where the body's box is cut in two for the world contacts. None: they meet the one box.
    pub cut: Option<Cut>,
}

/// The body's box cut at a height: a lower box for the body, and an upper one for what stands
/// above it (a cabin, a roll hoop), so that a pole at the bonnet does not push at the middle
/// between the sills and the roof. Together they reach from the body's lower edge to its upper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// The height it is cut at [m].
    pub y: f64,
    /// The two boxes from above, `(x0, x1, z0, z1)`.
    pub low: (f64, f64, f64, f64),
    pub high: (f64, f64, f64, f64),
}

/// The boxes that the world contacts meet: a shape's five pieces, the first of them the body or,
/// if it is cut, its lower part; and `UPPER`, the upper part.
pub const N_BOXES: usize = 6;
pub const UPPER: usize = 5;

/// The piece whose strength a box has: both parts of the body have the body's.
pub fn structure(piece: usize) -> usize {
    if piece == UPPER {
        0
    } else {
        piece
    }
}

/// The largest `CarShape::reach` that the contact search covers [m]; a car's file whose outline
/// is larger is refused (`model_outline`). The grid lists what is within its margin of the
/// origin (`ObstacleGrid::MARGIN`), and a contact in progress needs a little more than the
/// reach: a guard rail gives about 1 m (`RAIL`), and a corner that far past the rail's line has
/// the line at most the hypotenuse of the two from the origin.
pub const MAX_REACH: f64 = 3.3;
const _: () = assert!(
    MAX_REACH * MAX_REACH + 1.0 <= ObstacleGrid::MARGIN * ObstacleGrid::MARGIN,
    "the grid's margin is too small for the largest outline"
);

impl CarShape {
    pub fn new(pieces: [(f64, f64, f64, f64, f64); 5], piece_y: [(f64, f64); 5]) -> CarShape {
        let far = |a: f64, b: f64| (a * a).max(b * b);
        let reach = (pieces.iter().zip(&piece_y))
            .map(|(p, y)| (far(p.0, p.1) + far(y.0, y.1) + far(p.2, p.3)).sqrt())
            .fold(0.0, f64::max);
        CarShape {
            pieces,
            piece_y,
            reach,
            cut: None,
        }
    }

    /// A car that is one box, `(x0, x1, z0, z1)` between two heights, its wheels in it: a parked one's.
    /// (Its wheel corners are empty: `n_pieces`.)
    pub fn whole((x0, x1, z0, z1): (f64, f64, f64, f64), y: (f64, f64)) -> CarShape {
        let mut pieces = [(x0, x0, z0, z0, y.0); 5];
        pieces[0] = (x0, x1, z0, z1, y.0);
        CarShape::new(pieces, [y; 5])
    }

    /// How many of its five pieces there are: the body alone (`whole`), or all.
    fn n_pieces(&self) -> usize {
        let wheel = &self.pieces[1];
        if wheel.1 > wheel.0 {
            5
        } else {
            1
        }
    }

    /// How far ahead of the chassis' origin its foremost face is [m].
    pub fn nose(&self) -> f64 {
        self.pieces.iter().map(|p| p.1).fold(f64::MIN, f64::max)
    }
}

/// Elastic (loading and unloading) stiffness of one car piece face [N/m]: the stiff
/// line a crushed structure springs back along, which sets the rebound (F^2 / 2k: 1 kJ
/// at 140 kN, 7 kJ at 370 kN; a restitution of 0.1-0.15, as in barrier tests).
pub const K_CAR: f64 = 1.0e7;
/// Elastic stiffness of a W-beam guard rail at one contact before its posts yield [N/m].
pub const K_RAIL: f64 = 3.0e6;
/// Damping on the elastic part of the normal force [N s/m], capped at `DAMP_CAP` of
/// that force (no force jump at first touch, no pull when separating).
pub const C_CONTACT: f64 = 2.0e3;
pub const DAMP_CAP: f64 = 0.3;
/// Low-speed regularisation of the sliding friction [N s/m].
pub const CT_CONTACT: f64 = 1.5e4;
/// Guard-rail deflection is kept at nodes this far apart along each rail segment [m] ...
pub const RAIL_NODE: f64 = 0.5;
/// ... and a dent spreads to the neighbouring nodes with at most this slope (the beam
/// is continuous: a 1 m dent is about 10 m long).
pub const RAIL_SLOPE: f64 = 0.2;
/// Contacts of one car piece closer than this, with normals within ~30 degrees, are one
/// contact (a car corner at the joint of two rail segments) [m].
const MERGE_DIST: f64 = 1.0;
const MERGE_COS: f64 = 0.866;
/// Car piece faces: 0 front +x, 1 rear -x, 2 right +z, 3 left -z, 4 top +y, 5 bottom -y.
pub const N_FACES: usize = 6;

/// Force-deflection plateau (yield force) of a crushing structure: piecewise linear
/// through `(deflection [m], force [N])` knots, then a backstop of `back` N/m (the
/// structure is used up: engine block, bulkhead, a rail on its flattened posts) up to
/// `cap`, the most the whole load path can carry before it gives way (mounts shear, the
/// floor folds, the rail tears off its posts): beyond that it deforms at `cap`.
#[derive(Clone, Copy, Debug)]
pub struct Plateau {
    pub knots: [(f64, f64); 3],
    pub back: f64,
    pub cap: f64,
}

impl Plateau {
    pub fn force(&self, x: f64) -> f64 {
        let k = &self.knots;
        let f = if x <= k[0].0 {
            k[0].1
        } else if x <= k[1].0 {
            k[0].1 + (k[1].1 - k[0].1) * (x - k[0].0) / (k[1].0 - k[0].0)
        } else if x <= k[2].0 {
            k[1].1 + (k[2].1 - k[1].1) * (x - k[1].0) / (k[2].0 - k[1].0)
        } else {
            k[2].1 + self.back * (x - k[2].0)
        };
        f.min(self.cap)
    }
}

/// Car body crush (chassis piece 0), front face: nose cone and front frame bay, then the
/// engine and the footwell bulkhead. 70 kN rising to 160 kN at 0.6 m and 250 kN at
/// 1.1 m: about 70 kJ in the first 0.6 m, 170 kJ to 1.1 m (a light spaceframe car of
/// ~0.65 t; small cars in 50-56 km/h rigid-barrier tests average 15-25 g over 0.5-0.7 m).
/// At most 400 kN (62 g on the whole car): the engine mounts and bulkhead give way.
pub const BODY_FRONT: Plateau = Plateau {
    knots: [(0.0, 70e3), (0.6, 160e3), (1.1, 250e3)],
    back: 5e6,
    cap: 400e3,
};
/// Rear: rear frame, differential, fuel tank bay.
pub const BODY_REAR: Plateau = Plateau {
    knots: [(0.0, 60e3), (0.5, 120e3), (0.9, 200e3)],
    back: 5e6,
    cap: 300e3,
};
/// Sides: side tubes and panels; short (0.25-0.45 m to the seat), weaker.
pub const BODY_SIDE: Plateau = Plateau {
    knots: [(0.0, 35e3), (0.25, 60e3), (0.45, 120e3)],
    back: 5e6,
    cap: 200e3,
};
/// Top (the car on its roof or side against something): the roll hoop and the scuttle
/// hoop of an open car bend at 30-60 kN, then the cockpit sides fold.
pub const BODY_TOP: Plateau = Plateau {
    knots: [(0.0, 30e3), (0.25, 60e3), (0.5, 100e3)],
    back: 5e6,
    cap: 160e3,
};
/// Bottom: floor pan on the lower frame rails (dropped onto a rail or a wall top).
pub const BODY_BOTTOM: Plateau = Plateau {
    knots: [(0.0, 40e3), (0.15, 80e3), (0.3, 140e3)],
    back: 5e6,
    cap: 220e3,
};
/// Wheel corners (pieces 1-4: wheel, upright, wishbones, cycle wing), every face: the
/// wishbones bend at 25-45 kN, then the wheel is pushed into the frame.
pub const WHEEL: Plateau = Plateau {
    knots: [(0.0, 25e3), (0.3, 43e3), (0.8, 93e3)],
    back: 5e6,
    cap: 150e3,
};
/// W-beam guard rail on posts, lateral force at one contact against its deflection: the
/// posts start to turn in the soil at ~20 kN, post bending and beam tension build the
/// force to 60 kN at 0.45 m and 90 kN at 0.9 m, then the rail is taut on flattened posts
/// (stiff backstop: the deflection stays near 1 m) up to 250 kN, where the beam tears
/// off its posts (a 12-gauge W-beam splice holds ~400 kN of tension).
pub const RAIL: Plateau = Plateau {
    knots: [(0.0, 20e3), (0.45, 60e3), (0.9, 90e3)],
    back: 2e6,
    cap: 250e3,
};

/// Yield plateau of a car piece face (`N_FACES`).
pub fn car_plateau(piece: usize, face: usize) -> &'static Plateau {
    match (structure(piece), face) {
        (0, 0) => &BODY_FRONT,
        (0, 1) => &BODY_REAR,
        (0, 4) => &BODY_TOP,
        (0, 5) => &BODY_BOTTOM,
        (0, _) => &BODY_SIDE,
        _ => &WHEEL,
    }
}

/// What crush has left of a wheel corner's box along the car, up and across it [m]; 0: used up.
/// Its length and height are the box's own, measured from the model's wheel and what stands round
/// it. Across, it lasts at least until the body's side has been pressed for `soft`, so that the
/// body bears before the corner has let go (how far it is pressed by then is assumed). None: the
/// body, whose depth is in its plateaus.
fn left_of_corner(
    kin: &CarKin,
    crush: &[[f64; N_FACES]; N_BOXES],
    piece: usize,
) -> Option<[f64; 3]> {
    if structure(piece) == 0 {
        return None;
    }
    let shape = kin.shape;
    let ((x0, x1, z0, z1, _), (y0, y1)) = (shape.pieces[piece], shape.piece_y[piece]);
    let body = shape.pieces[0];
    let to_body = if z0 + z1 > 0.0 {
        z1 - body.3
    } else {
        body.2 - z0
    };
    let across = (z1 - z0).max(to_body + kin.soft);
    let c = &crush[piece];
    Some([
        (x1 - x0 - c[0] - c[1]).max(0.0),
        (y1 - y0 - c[4] - c[5]).max(0.0),
        (across - c[2] - c[3]).max(0.0),
    ])
}

/// Whether a thing whose top is at `top` (world) passes under the body where the wheel corner `piece`
/// is: the corner alone meets it, and nothing behind it takes over when it is used up.
fn under_the_body(kin: &CarKin, piece: usize, top: f64) -> bool {
    if structure(piece) == 0 {
        return false;
    }
    let ((x0, x1, z0, z1, _), (y0, y1)) = (kin.shape.pieces[piece], kin.shape.piece_y[0]);
    let at = |y: f64| Point3::new(0.5 * (x0 + x1), y, 0.5 * (z0 + z1));
    // (On her roof the body's top is the lower one.)
    [y0, y1]
        .iter()
        .all(|&y| kin.pose.transform_point(&at(y)).y > top)
}

/// How much of its plateau a wheel corner still has with that much `left` of it
/// (`left_of_corner`): all, until the last `soft`, over which it goes evenly to nothing, so that
/// it is not let go all at once (at speed a tick takes more of it). `soft` is how far the car's tyre gives before the rim bears
/// (`Rim::bottoming`): the last of the corner that a wall comes to from the front or the rear is
/// the far side of the tyre, which has no metal in it. That the strength goes evenly, and over
/// the same length the other ways, is assumed. (150 kN over the 85 mm of la Scheggia's falls by
/// 1.8 MN/m. While that is less than the softest contact's stiffness, a rail's in series with the
/// car's, 2.3 MN/m, the crush stays a single answer: a test holds every car to it.)
fn corner_strength(left: [f64; 3], soft: f64) -> f64 {
    let least = left.into_iter().fold(f64::INFINITY, f64::min);
    (least / soft).clamp(0.0, 1.0)
}

/// The shortest way over which a wheel corner's strength may go to nothing [m] (68 mm): shorter, it
/// would fall faster than the softest contact pushes back (`corner_strength`), and the crush would
/// have more than one answer. A tyre that gives less, a low one on a player's car, counts as this.
/// (The game's own cars' give more. The 5 % on top is a margin of ours.)
pub(crate) const LEAST_SOFT: f64 = 1.05 * WHEEL.cap * (1.0 / K_CAR + 1.0 / K_RAIL);

/// Sliding friction against an obstacle (steel rail / pole on the body 0.4, concrete 0.5).
pub fn friction(kind: ObstacleKind) -> f64 {
    match kind {
        ObstacleKind::Rail | ObstacleKind::Pole | ObstacleKind::ParkedCar => 0.4,
        ObstacleKind::Barrier | ObstacleKind::Wall | ObstacleKind::Shrub => 0.5,
    }
}
/// The largest of `friction`.
pub const MU_MAX: f64 = 0.5;

/// Most total force [N] one car piece face can put on the car: its elastic normal force
/// is at most the plateau's cap (`resolve` keeps every face on or under its plateau),
/// damping adds at most `DAMP_CAP`, friction at most `MU_MAX` of the normal force.
pub fn face_force_bound(piece: usize, face: usize) -> f64 {
    car_plateau(piece, face).cap * (1.0 + DAMP_CAP) * (1.0 + MU_MAX * MU_MAX).sqrt()
}

/// Which side / face a contact was first made on, kept while it lasts (a deep crush must
/// not flip the contact to the far side of a car piece or of a rail line).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stick {
    /// Side of the obstacle line the car is on (+1 / -1; 0 for a point obstacle).
    side: i8,
    /// Car piece face taking the load.
    face: u8,
    /// 0: the line of a segment; 1 / 2: its first / second end (a post: 1).
    end: u8,
    /// Resting on the top of a line obstacle (normal up).
    top: bool,
    /// Post or end contact: the direction the obstacle pushes the car, chassis frame.
    dir: [f64; 3],
    /// A wheel corner's on a thing that nothing behind it holds: too low for the body
    /// (`under_the_body`), or the body lies on it. Once so, it stays so while they touch: she dips
    /// and leans on it as the corner is crushed.
    low: bool,
}

/// Largest permanent deflection of any guard rail [m].
#[cfg(test)]
pub fn max_rail_deflection(changes: &Changes) -> f64 {
    changes.bends().fold(0.0, |m, (_, q)| q.abs().max(m))
}

/// The unit ground direction to the left of a rail piece from `a` to `b` (x, z; up is
/// +y): the side `What::Bend` counts up to.
pub fn rail_left(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dz);
    [dz / len, -dx / len]
}

/// The rail pieces joined to an end of rail obstacle `o` (`end` 0: its a, 1: its b), in
/// obstacle order: (obstacle, its node at the joint, whether it runs the same way as
/// `o`, on from it or up to it; the other way round it meets `o` end to like end).
pub fn rail_joined(layout: &Layout, o: u32, end: usize) -> Vec<(u32, usize, bool)> {
    let Shape::Segment { a, b, .. } = layout.obstacles[o as usize].shape else {
        return Vec::new();
    };
    let end_at = [a, b][end];
    let near: Vec<u32> = match &layout.grid {
        Some(g) => g.query(end_at[0], end_at[1]).to_vec(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    let mut out = Vec::new();
    for i in near {
        let ob = &layout.obstacles[i as usize];
        let (ObstacleKind::Rail, Shape::Segment { a: na, b: nb, .. }) = (ob.kind, ob.shape) else {
            continue;
        };
        if i == o {
            continue;
        }
        let nlen = (nb[0] - na[0]).hypot(nb[1] - na[1]);
        let close = |p: [f64; 2]| (p[0] - end_at[0]).hypot(p[1] - end_at[1]) < 0.05;
        if close(na) {
            out.push((i, 0, end == 1));
        } else if close(nb) {
            out.push((i, (nlen / RAIL_NODE).round() as usize, end == 0));
        }
    }
    out
}

/// A car's contact memory: permanent crush of every car piece face (reset with the car)
/// and the sides / faces of the contacts in progress. (The rails' deflection is the
/// world's: `changes::Changes`.)
#[derive(Clone, Debug, Default)]
pub struct ContactState {
    /// Permanent crush per car piece and face (`N_FACES`) [m].
    pub crush: [[f64; N_FACES]; N_BOXES],
    sticks: Vec<((u8, u32, u8), Stick)>,
    /// Per piece face in contact: the energy the contact may still give back [J] (see
    /// `resolve`).
    tank: [[f64; N_FACES]; N_BOXES],
}

impl ContactState {
    /// A new (or repaired) car: no crush, no contact in progress. The rails stay bent.
    pub fn reset_car(&mut self) {
        self.crush = [[0.0; N_FACES]; N_BOXES];
        self.sticks.clear();
        self.tank = [[0.0; N_FACES]; N_BOXES];
    }

    /// Whether a contact with obstacle `o` is in progress.
    pub fn touches(&self, o: u32) -> bool {
        self.sticks.iter().any(|s| s.0 .1 == o)
    }

    /// Largest crush of any car piece face [m].
    pub fn max_crush(&self) -> f64 {
        self.crush.iter().flatten().cloned().fold(0.0, f64::max)
    }
}

/// Rigid-body snapshot of the car used by all contact code during one tick.
#[derive(Clone, Copy)]
pub struct CarKin<'a> {
    pub pose: Isometry3<f64>,
    pub cg: Point3<f64>,
    pub v: Vector3<f64>,
    /// Angular velocity, world axes.
    pub w: Vector3<f64>,
    /// The car's outline.
    pub shape: &'a CarShape,
    /// How far its tyres give before the rim bears [m] (`Rim::bottoming`), `LEAST_SOFT` at least.
    pub soft: f64,
}

impl CarKin<'_> {
    /// The roadster's, for the tests.
    #[cfg(test)]
    pub fn of(car: &Car) -> CarKin<'static> {
        CarKin::with_shape(car, crate::cars::CarKind::Scheggia.shape())
    }

    pub fn with_shape(car: &Car, shape: &'static CarShape) -> CarKin<'static> {
        let pose = car.chassis_pose();
        CarKin {
            pose,
            cg: car.cg_position(),
            v: car.velocity(),
            w: pose.rotation * car.angular_velocity(),
            shape,
            soft: car.params().rim.bottoming.max(LEAST_SOFT),
        }
    }

    fn is_finite(&self) -> bool {
        self.pose
            .translation
            .vector
            .iter()
            .chain(self.pose.rotation.coords.iter())
            .chain(self.v.iter())
            .chain(self.w.iter())
            .chain(self.cg.coords.iter())
            .all(|x| x.is_finite())
    }

    /// World velocity of a world point attached to the chassis.
    pub fn point_velocity(&self, p: &Point3<f64>) -> Vector3<f64> {
        self.v + self.w.cross(&(p - self.cg))
    }

    /// Chassis-frame (x, z) of a world point.
    /// A world point (x, z) on the level of the car's height `y` (car frame): the world
    /// vertical through it, taken at the world height of the car's origin column at `y`
    /// (not at world height `y`: far above sea level a small roll would shift it sideways).
    pub fn to_local2(&self, p: [f64; 2], y: f64) -> [f64; 2] {
        let wy = self.to_world(0.0, y, 0.0).y;
        let l = self
            .pose
            .inverse_transform_point(&Point3::new(p[0], wy, p[1]));
        [l.x, l.z]
    }

    pub fn to_world(&self, x: f64, y: f64, z: f64) -> Point3<f64> {
        self.pose.transform_point(&Point3::new(x, y, z))
    }

    /// Horizontal world direction of a chassis-frame (x, z) direction.
    pub fn dir_to_world(&self, dx: f64, dz: f64) -> Vector3<f64> {
        let d = self.pose.rotation * Vector3::new(dx, 0.0, dz);
        let h = Vector3::new(d.x, 0.0, d.z);
        let n = h.norm();
        if n > 1e-9 {
            h / n
        } else {
            Vector3::new(dx, 0.0, dz)
        }
    }
}

/// One resolved contact: force on the car at a world point.
#[derive(Clone, Copy, Debug)]
pub struct ContactForce {
    pub point: Point3<f64>,
    pub force: Vector3<f64>,
    /// Elastic penetration left after crush and rail deflection [m] (a few cm at most).
    pub depth: f64,
    /// Permanent crush of the car piece face taking this contact [m].
    pub crush: f64,
    /// Permanent deflection of the guard rail at this contact [m] (0 for rigid things).
    pub deflection: f64,
    /// Car piece and face (`N_FACES`) taking it.
    pub piece: u8,
    pub face: u8,
    /// The obstacle that pushes, by its number.
    pub obstacle: u32,
}

/// Distance from `p` to the segment a-b and the parameter of the closest point.
fn seg_dist(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    ((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]), t)
}

/// A geometric contact before the force law: overlap `depth` of the undeformed car piece
/// with the undeflected obstacle, normal `n` (pushes the car), the car piece face loaded.
#[derive(Clone, Copy, Debug)]
struct Hit {
    piece: usize,
    face: usize,
    depth: f64,
    n: Vector3<f64>,
    point: Point3<f64>,
    kind: ObstacleKind,
    /// The obstacle's number.
    obstacle: u32,
    /// What of the obstacle gives way: a guard rail's node, a parked car's face (none: nothing).
    gives: Option<usize>,
    /// How much of the box's height meets it [m] (`body_share`).
    tall: f64,
    /// A wheel corner's that nothing behind it takes over from (`Stick::low`).
    low: bool,
}

/// Face of a car piece loaded by a push in the local direction (dx, dz): front / rear
/// within 50 degrees of the car's axis (an oblique corner hit crushes the front or rear
/// structure behind that corner, not the short side), else a side.
pub(crate) fn face_of(dx: f64, dz: f64) -> usize {
    if dx.abs() * 1.19 >= dz.abs() {
        if dx > 0.0 {
            0
        } else {
            1
        }
    } else if dz > 0.0 {
        2
    } else {
        3
    }
}

/// Face loaded by an obstacle lying in the chassis-frame direction `d` from the car:
/// top / bottom when that is mostly along the car's vertical axis (the car on its side
/// or roof, or resting on something), else as `face_of`.
fn face_of3(d: Vector3<f64>) -> usize {
    if d.y.abs() > d.x.abs().max(d.z.abs()) {
        if d.y > 0.0 {
            4
        } else {
            5
        }
    } else {
        face_of(d.x, d.z)
    }
}

/// Box corner index bits: 1 = x1, 2 = y1, 4 = z1; the 12 edges join corners one bit apart.
const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// World corners of car piece `pi`'s box.
fn piece_box(kin: &CarKin, pi: usize) -> [Point3<f64>; 8] {
    let (x0, x1, z0, z1, _) = kin.shape.pieces[pi];
    box_at(kin, (x0, x1, z0, z1), kin.shape.piece_y[pi])
}

/// World corners of a box of the chassis frame.
fn box_at(
    kin: &CarKin,
    (x0, x1, z0, z1): (f64, f64, f64, f64),
    (y0, y1): (f64, f64),
) -> [Point3<f64>; 8] {
    std::array::from_fn(|i| {
        kin.to_world(
            if i & 1 != 0 { x1 } else { x0 },
            if i & 2 != 0 { y1 } else { y0 },
            if i & 4 != 0 { z1 } else { z0 },
        )
    })
}

/// Vertices of the part of a box (world corners `c`) between the heights `y[0]` and
/// `y[1]`: the corners inside and where its edges cross those two levels. Empty when the
/// box is all above or all below.
fn clip_slab(c: &[Point3<f64>; 8], y: [f64; 2], out: &mut Vec<Point3<f64>>) {
    out.clear();
    out.extend(c.iter().filter(|p| p.y >= y[0] && p.y <= y[1]));
    for &(i, j) in &BOX_EDGES {
        let (a, b) = (c[i], c[j]);
        for h in y {
            if h.is_finite() && (a.y - h) * (b.y - h) < 0.0 {
                out.push(a + (b - a) * ((h - a.y) / (b.y - a.y)));
            }
        }
    }
}

/// Convex hull of the points' ground positions (x, z), counter-clockwise in (x, z).
fn hull2(pts: &[Point3<f64>], out: &mut Vec<[f64; 2]>) {
    let mut p: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.z]).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    out.clear();
    if p.len() < 3 {
        out.extend(p);
        return;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    for &q in &p {
        while out.len() >= 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
            out.pop();
        }
        out.push(q);
    }
    let lower = out.len() + 1;
    for &q in p.iter().rev().skip(1) {
        while out.len() >= lower && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
            out.pop();
        }
        out.push(q);
    }
    out.pop();
}

/// Closest point of a convex polygon (`hull2`) to `p`, the unit normal from the polygon
/// toward `p` (outward through the nearest edge when `p` is inside), and the signed
/// distance (negative inside).
fn hull_closest(h: &[[f64; 2]], p: [f64; 2]) -> ([f64; 2], [f64; 2], f64) {
    let n = h.len();
    if n == 1 {
        let d = [p[0] - h[0][0], p[1] - h[0][1]];
        let len = d[0].hypot(d[1]);
        return if len > 1e-12 {
            (h[0], [d[0] / len, d[1] / len], len)
        } else {
            (h[0], [1.0, 0.0], 0.0)
        };
    }
    let edges = if n == 2 { 1 } else { n };
    let mut inside = n >= 3;
    let (mut best_d, mut best_q, mut best_out) = (f64::INFINITY, h[0], [1.0, 0.0]);
    let (mut in_d, mut in_out) = (f64::INFINITY, [1.0, 0.0]);
    for i in 0..edges {
        let (a, b) = (h[i], h[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let el = e[0].hypot(e[1]).max(1e-12);
        let out = [e[1] / el, -e[0] / el];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let t = ((ap[0] * e[0] + ap[1] * e[1]) / (el * el)).clamp(0.0, 1.0);
        let q = [a[0] + t * e[0], a[1] + t * e[1]];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if d < best_d {
            (best_d, best_q, best_out) = (d, q, out);
        }
        // Distance inside, through this edge.
        let s = -(ap[0] * out[0] + ap[1] * out[1]);
        if s <= 0.0 {
            inside = false;
        } else if s < in_d {
            (in_d, in_out) = (s, out);
        }
    }
    if inside {
        return (
            [p[0] + in_out[0] * in_d, p[1] + in_out[1] * in_d],
            in_out,
            -in_d,
        );
    }
    let nrm = if best_d > 1e-12 {
        [(p[0] - best_q[0]) / best_d, (p[1] - best_q[1]) / best_d]
    } else {
        best_out
    };
    (best_q, nrm, best_d)
}

/// A piece (the vertices `pts` of its part in the obstacle's height range) against the
/// line through a-b (radius `r`), the car on side `side`: the overlap of the deepest
/// vertex beyond the line within the segment's span; the contact point is the
/// depth-weighted mean of the vertices beyond it (the middle of a face lying flat on it,
/// at the height of the overlap). None when no vertex is beyond it.
fn line_hit(
    pts: &[Point3<f64>],
    la: [f64; 2],
    lb: [f64; 2],
    r: f64,
    side: f64,
) -> Option<(f64, [f64; 2], Point3<f64>, f64)> {
    let d = [lb[0] - la[0], lb[1] - la[1]];
    let len = d[0].hypot(d[1]);
    let u = [d[0] / len, d[1] / len];
    let n = [-side * u[1], side * u[0]];
    let (mut depth, mut w, mut pw) = (0.0f64, 0.0, Vector3::zeros());
    for v in pts {
        let rel = [v.x - la[0], v.z - la[1]];
        let tv = rel[0] * u[0] + rel[1] * u[1];
        let sv = rel[0] * n[0] + rel[1] * n[1];
        if (0.0..=len).contains(&tv) && sv < r {
            let dv = r - sv;
            depth = depth.max(dv);
            w += dv;
            pw += v.coords * dv;
        }
    }
    if depth <= 0.0 {
        return None;
    }
    let p = Point3::from(pw / w);
    let t = (((p.x - la[0]) * u[0] + (p.z - la[1]) * u[1]) / len).clamp(0.0, 1.0);
    Some((depth, n, p, t))
}

/// A post (or the end cap of a segment) at `e`, radius `r`, pushing the car along the
/// ground direction `n` against the polygon `hull`: the overlap measured along `n` (a
/// post deeper than half the piece does not jump to the far side) and the car's surface
/// point there. None when the post is off the polygon's extent across `n`.
fn post_along(hull: &[[f64; 2]], e: [f64; 2], r: f64, n: [f64; 2]) -> Option<(f64, [f64; 2])> {
    let t = [-n[1], n[0]];
    let (mut s, mut t0, mut t1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for v in hull {
        let rel = [v[0] - e[0], v[1] - e[1]];
        s = s.min(rel[0] * n[0] + rel[1] * n[1]);
        let tv = rel[0] * t[0] + rel[1] * t[1];
        t0 = t0.min(tv);
        t1 = t1.max(tv);
    }
    if !(t0 <= 0.0 && t1 >= 0.0) || r - s <= 0.0 {
        return None;
    }
    Some((r - s, [e[0] + n[0] * s, e[1] + n[1] * s]))
}

/// Penetration of the top edges of a line obstacle (the lines at height `ytop` along a-b,
/// at its centre line and `r` either side) into face `face` of a box (world corners
/// `c`): the deepest point of those lines inside the box, measured along the face's
/// outward normal `o` behind the face. Returns (depth, point on the edge, `o`). The force
/// on the car then acts at that fixed edge point along -`o`, so the rate of the depth is
/// exactly the car's approach speed there and the contact does no work it did not take.
fn face_line_depth(
    c: &[Point3<f64>; 8],
    face: usize,
    a: [f64; 2],
    b: [f64; 2],
    r: f64,
    ytop: f64,
) -> Option<(f64, Point3<f64>, Vector3<f64>)> {
    let e = [c[1] - c[0], c[2] - c[0], c[4] - c[0]];
    let len_e = [e[0].norm(), e[1].norm(), e[2].norm()];
    let unit = [e[0] / len_e[0], e[1] / len_e[1], e[2] / len_e[2]];
    let (k, sgn) = match face {
        0 => (0, 1.0),
        1 => (0, -1.0),
        2 => (2, 1.0),
        3 => (2, -1.0),
        4 => (1, 1.0),
        _ => (1, -1.0),
    };
    let o = unit[k] * sgn;
    let plane = if sgn > 0.0 { c[0] + e[k] } else { c[0] };
    let h = o.dot(&plane.coords);
    let d = Vector3::new(b[0] - a[0], 0.0, b[1] - a[1]);
    let len = d.norm();
    if len < 1e-9 {
        return None;
    }
    let u = d / len;
    let side = Vector3::new(-u.z, 0.0, u.x);
    let mut best: Option<(f64, Point3<f64>)> = None;
    for off in [-r, 0.0, r] {
        let q0 = Point3::new(a[0], ytop, a[1]) + side * off;
        // The part of the line inside the box: 0 <= unit_j . (q - c0) <= |e_j| for all j.
        let (mut t0, mut t1) = (0.0f64, len);
        for j in 0..3 {
            let alpha = unit[j].dot(&(q0 - c[0]));
            let beta = unit[j].dot(&u);
            if beta.abs() < 1e-12 {
                if alpha < 0.0 || alpha > len_e[j] {
                    t1 = -1.0;
                }
                continue;
            }
            let (ta, tb) = ((0.0 - alpha) / beta, (len_e[j] - alpha) / beta);
            t0 = t0.max(ta.min(tb));
            t1 = t1.min(ta.max(tb));
        }
        if t1 < t0 {
            continue;
        }
        for t in [t0, t1] {
            let q = q0 + u * t;
            let depth = h - o.dot(&q.coords);
            if depth > 0.0 && best.is_none_or(|bst| depth > bst.0) {
                best = Some((depth, q));
            }
        }
    }
    best.map(|(depth, q)| (depth, q, o))
}

/// The ends of a line obstacle with its round ends: a and b, each `r` farther out.
fn beyond_the_ends(a: [f64; 2], b: [f64; 2], r: f64) -> ([f64; 2], [f64; 2]) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = r / d[0].hypot(d[1]).max(1e-9);
    (
        [a[0] - k * d[0], a[1] - k * d[1]],
        [b[0] + k * d[0], b[1] + k * d[1]],
    )
}

/// Ground direction of a chassis-frame direction (None when it is nearly vertical).
fn ground_dir(kin: &CarKin, d: [f64; 3]) -> Option<[f64; 2]> {
    let w = kin.pose.rotation * Vector3::new(d[0], d[1], d[2]);
    let l = w.x.hypot(w.z);
    (l > 0.3).then(|| [w.x / l, w.z / l])
}

/// Chassis-frame direction of a world ground direction.
fn body_dir(kin: &CarKin, n: [f64; 2]) -> Vector3<f64> {
    kin.pose.rotation.inverse() * Vector3::new(n[0], 0.0, n[1])
}

/// One car piece against the capsule a-b of radius `r` (a = b: a post): `pts` are the
/// vertices of the piece's part in the obstacle's height range, `hull` their ground
/// polygon, `ymid` their mean height. `stick`: how this contact was made, if it is in
/// progress. Returns the overlap, the ground normal (pushing the car), the contact point,
/// the parameter along a-b, and how the contact is made (to remember).
#[allow(clippy::too_many_arguments)]
fn capsule_hit(
    kin: &CarKin,
    pts: &[Point3<f64>],
    hull: &[[f64; 2]],
    ymid: f64,
    la: [f64; 2],
    lb: [f64; 2],
    r: f64,
    stick: Option<Stick>,
    side_hint: impl FnOnce() -> Option<i8>,
    centre: [f64; 2],
) -> Option<(f64, [f64; 2], Point3<f64>, f64, Stick)> {
    let d = [lb[0] - la[0], lb[1] - la[1]];
    let len = d[0].hypot(d[1]);
    let degenerate = len <= 1e-9;
    let at3 = |q: [f64; 2]| Point3::new(q[0], ymid, q[1]);
    // A contact in progress keeps its side, face and push direction while it lasts.
    if let Some(st) = stick {
        if st.end != 0 || degenerate {
            let (e, t) = if st.end == 2 { (lb, 1.0) } else { (la, 0.0) };
            if let Some(n) = ground_dir(kin, st.dir) {
                if let Some((dp, p)) = post_along(hull, e, r, n) {
                    return Some((dp, n, at3(p), t, st));
                }
            }
        } else if let Some((dp, n, p, t)) = line_hit(pts, la, lb, r, st.side as f64) {
            return Some((dp, n, p, t, st));
        }
    }
    // New contact: closest approach of the segment to the polygon (the distance from a
    // convex polygon to a point moving along the segment is convex in the parameter:
    // golden-section search for its minimum).
    let at = |t: f64| [la[0] + t * d[0], la[1] + t * d[1]];
    let f = |t: f64| hull_closest(hull, at(t)).2;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    if !degenerate {
        let g = 0.618_033_988_749_895;
        let (mut t1, mut t2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        let (mut f1, mut f2) = (f(t1), f(t2));
        for _ in 0..30 {
            if f1 < f2 {
                hi = t2;
                t2 = t1;
                f2 = f1;
                t1 = hi - g * (hi - lo);
                f1 = f(t1);
            } else {
                lo = t1;
                t1 = t2;
                f1 = f2;
                t2 = lo + g * (hi - lo);
                f2 = f(t2);
            }
        }
    }
    let tc = 0.5 * (lo + hi);
    let (q, nrm, dist) = hull_closest(hull, at(tc));
    if r - dist <= 0.0 {
        return None;
    }
    // Pushed away from the post: the obstacle lies along `nrm` from the car.
    let post = |end: u8, side: i8| {
        let n = [-nrm[0], -nrm[1]];
        let b = body_dir(kin, n);
        let st = Stick {
            side,
            face: face_of3(-b) as u8,
            end,
            top: false,
            dir: [b.x, b.y, b.z],
            low: false,
        };
        Some((r - dist, n, at3(q), tc, st))
    };
    if degenerate {
        return post(1, 0);
    }
    // The side of the line the car is on: that of a contact in progress on this line or
    // the one it continues, else the side the car body's centre is on (a wheel corner
    // may already be past the line of the next rail segment when the car slides along).
    // (A line contact in progress whose side no longer finds the line, no corner of the
    // piece being within the segment's span, becomes a contact with the segment's end,
    // not a line contact on the other side: the body's centre may be past the
    // undeflected line of a rail pushed back further than half the car's width, and the
    // side its centre is on would push it on through.)
    let side_hint = stick
        .filter(|st| st.side != 0)
        .map(|st| st.side)
        .or_else(side_hint);
    let c = [centre[0] - la[0], centre[1] - la[1]];
    let side = match side_hint {
        Some(sd) => sd as f64,
        None if c[0] * -d[1] + c[1] * d[0] >= 0.0 => 1.0,
        None => -1.0,
    };
    if let Some((dp, n, p, t)) = line_hit(pts, la, lb, r, side) {
        let st = Stick {
            side: side as i8,
            face: face_of3(-body_dir(kin, n)) as u8,
            end: 0,
            top: false,
            dir: [0.0; 3],
            low: false,
        };
        return Some((dp, n, p, t, st));
    }
    // The end of the segment against the car.
    post(if tc < 0.5 { 1 } else { 2 }, side as i8)
}

/// How far along a rail or wall polyline the side of a contact in progress is passed on
/// [m]: past the length of a car (a car sliding along a rail touches it at its corners,
/// some 1 m segments apart; assumed).
const HINT_REACH: f64 = 6.0;

/// The segments of the polyline segment `oi` (a-b) belongs to, within `HINT_REACH` along
/// it either way, nearest first: each of the same kind (a wall joined to a rail's end does
/// not take its side), joined end to end to the last (within 5 cm) and running within 30
/// degrees of a-b, the straightest at a fork, with +1 / -1 when its left / right normal is
/// a-b's / the opposite.
fn chain(layout: &Layout, oi: u32, (a, b): ([f64; 2], [f64; 2])) -> Vec<(u32, i8)> {
    let mut out: Vec<(u32, i8, f64)> = Vec::new();
    let d = [b[0] - a[0], b[1] - a[1]];
    let dl = d[0].hypot(d[1]);
    let kind = layout.obstacles[oi as usize].kind;
    let all: Vec<u32> = match layout.grid {
        Some(_) => Vec::new(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    for start in [a, b] {
        let (mut cur, mut end, mut run) = (oi, start, 0.0);
        while run < HINT_REACH {
            let near = match &layout.grid {
                Some(g) => g.query(end[0], end[1]),
                None => &all[..],
            };
            let next = near.iter().filter_map(|&i| {
                if i == cur
                    || i == oi
                    || out.iter().any(|x| x.0 == i)
                    || layout.obstacles[i as usize].kind != kind
                {
                    return None;
                }
                let Shape::Segment { a: na, b: nb, .. } = layout.obstacles[i as usize].shape else {
                    return None;
                };
                let close = |p: [f64; 2]| (p[0] - end[0]).hypot(p[1] - end[1]) < 0.05;
                let far = if close(na) {
                    nb
                } else if close(nb) {
                    na
                } else {
                    return None;
                };
                let e = [nb[0] - na[0], nb[1] - na[1]];
                let el = e[0].hypot(e[1]);
                let c = (d[0] * e[0] + d[1] * e[1]) / (dl * el).max(1e-12);
                (c.abs() > 0.866).then_some((i, c, far, el))
            });
            // At a fork, the straightest continuation.
            let Some((i, c, far, len)) = next.max_by(|x, y| x.1.abs().total_cmp(&y.1.abs())) else {
                break;
            };
            out.push((i, if c > 0.0 { 1 } else { -1 }, run));
            (cur, end, run) = (i, far, run + len);
        }
    }
    out.sort_by(|x, y| x.2.total_cmp(&y.2));
    out.into_iter().map(|(i, sign, _)| (i, sign)).collect()
}

/// Side of the line a-b (sub-line `sub` of obstacle `oi`) a contact in progress is on:
/// another car piece on the same line, or any piece on a segment of the same polyline
/// within `HINT_REACH` (`chain`), its side carried over.
fn side_hint<'a>(
    layout: &Layout,
    oi: u32,
    sub: u8,
    ab: ([f64; 2], [f64; 2]),
    sticks: impl Iterator<Item = &'a ((u8, u32, u8), Stick)> + Clone,
) -> Option<i8> {
    let lines = || sticks.clone().filter(|(_, st)| st.end == 0 && !st.top);
    if let Some((_, st)) = lines().find(|((_, o, sb), _)| *o == oi && *sb == sub) {
        return Some(st.side);
    }
    if sub != 0 || lines().all(|((_, _, sb), _)| *sb != 0) {
        return None;
    }
    // The nearest segment along the chain with a contact in progress.
    chain(layout, oi, ab).into_iter().find_map(|(o, sign)| {
        lines()
            .find(|((_, so, sb), _)| *so == o && *sb == 0)
            .map(|(_, st)| st.side * sign)
    })
}

/// The contact that the body's other part has on the line `sub` of obstacle `oi` (true: on this
/// very line), or on the nearest segment of the same polyline (as `side_hint`). `others`: that
/// part's contacts, this tick's first.
fn other_part<'a>(
    layout: &Layout,
    oi: u32,
    sub: u8,
    ab: ([f64; 2], [f64; 2]),
    others: impl Iterator<Item = &'a ((u8, u32, u8), Stick)> + Clone,
) -> Option<(&'a ((u8, u32, u8), Stick), bool)> {
    if let Some(e) = others.clone().find(|((_, o, s), _)| (*o, *s) == (oi, sub)) {
        return Some((e, true));
    }
    // (Of a polyline's segments, not their ends.)
    let lines = || (others.clone()).filter(|((_, _, s), st)| *s == 0 && st.end == 0);
    if sub != 0 || ab.0 == ab.1 || lines().next().is_none() {
        return None;
    }
    let on = |(o, _)| lines().find(|((_, so, _), _)| *so == o);
    let e = chain(layout, oi, ab).into_iter().find_map(on)?;
    Some((e, false))
}

/// Does another segment start at the end `e.0` of segment `oi` (other end `e.1`) and go
/// on within 30 degrees of straight?
fn continues_straight(layout: &Layout, oi: u32, e: ([f64; 2], [f64; 2])) -> bool {
    let (end, other) = e;
    let d = [end[0] - other[0], end[1] - other[1]];
    let dl = d[0].hypot(d[1]);
    let near: Vec<u32> = match &layout.grid {
        Some(g) => g.query(end[0], end[1]).to_vec(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    near.into_iter().any(|i| {
        let Shape::Segment { a, b, .. } = layout.obstacles[i as usize].shape else {
            return false;
        };
        let close = |p: [f64; 2]| (p[0] - end[0]).hypot(p[1] - end[1]) < 0.05;
        let q = if close(a) {
            b
        } else if close(b) {
            a
        } else {
            return false;
        };
        let f = [q[0] - end[0], q[1] - end[1]];
        let fl = f[0].hypot(f[1]);
        i != oi && fl > 1e-6 && (d[0] * f[0] + d[1] * f[1]) > 0.866 * dl * fl
    })
}

/// The permanent crush per car piece face and the guard rails' deflection
/// (`ContactState::crush`, `Changes::bend`).
type Memory<'a> = (&'a [[f64; N_FACES]; N_BOXES], &'a Changes);

/// Permanent deflection of node `k` of the rail obstacle `ob` [m].
fn rail_deflection(changes: &Changes, ob: &Obstacle, k: usize) -> f64 {
    RailId::of(ob).map_or(0.0, |r| changes.bend(r, k, At::Now).abs())
}

/// Per-tick scratch geometry of the car: its boxes (the last is `UPPER`, for a body that is
/// cut), and the centre of the whole body, cut or not.
struct CarGeom {
    boxes: [[Point3<f64>; 8]; N_BOXES],
    count: usize,
    /// For a body that is cut: the lower part up to the body's highest point, and the upper part
    /// down to its lowest. What presses the floor or the roof in is measured in these, so that it
    /// does not come out at the cut.
    whole: Option<[[Point3<f64>; 8]; 2]>,
    centre: Point3<f64>,
}

impl CarGeom {
    fn of(kin: &CarKin) -> CarGeom {
        let mut boxes = std::array::from_fn(|i| piece_box(kin, structure(i)));
        let c = boxes[0].iter().fold(Vector3::zeros(), |s, p| s + p.coords) / 8.0;
        let (mut count, mut whole) = (kin.shape.n_pieces(), None);
        if let Some(cut) = &kin.shape.cut {
            let (lo, hi) = kin.shape.piece_y[0];
            whole = Some([cut.low, cut.high].map(|plan| box_at(kin, plan, (lo, hi))));
            boxes[0] = box_at(kin, cut.low, (lo, cut.y));
            boxes[UPPER] = box_at(kin, cut.high, (cut.y, hi));
            count = N_BOXES;
        }
        CarGeom {
            boxes,
            count,
            whole,
            centre: Point3::from(c),
        }
    }

    /// Is some of a line of the radius `r` within the ground that a cut body's box covers?
    fn over(&self, a: [f64; 2], b: [f64; 2], r: f64) -> bool {
        let Some(whole) = &self.whole else {
            return false;
        };
        let ground = |of: fn(&Point3<f64>) -> f64| {
            (whole.iter().flatten().map(of))
                .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
        };
        let meets =
            |k: usize, (lo, hi): (f64, f64)| a[k].min(b[k]) - r <= hi && a[k].max(b[k]) + r >= lo;
        meets(0, ground(|p| p.x)) && meets(1, ground(|p| p.z))
    }

    /// The box that a contact on the face `face` of box `pi` is measured in when the car lies on
    /// an edge.
    fn lying(&self, pi: usize, face: usize) -> &[Point3<f64>; 8] {
        match (&self.whole, pi, face) {
            (Some([low, _]), 0, 5) => low,
            (Some([_, high]), UPPER, 4) => high,
            _ => &self.boxes[pi],
        }
    }
}

/// A wall presses both parts of a body that is cut on one face: the lower part's, which is judged
/// as one box's is, when it comes to the wall and on every new segment of it. While both touch, a
/// face can only be pressed inwards: where the wall would push the upper part out of that face (its end may be
/// nearest to the cabin's rear while the body slides along it), the lower part alone is pushed.
/// Not where the lower part is pressed on its top: the bonnet and the roof are two surfaces, one above
/// the other. A wall's end that slides along the bonnet of a car on her side comes to the cabin's
/// windscreen or rear, and the cabin meets it with that, from its first touch on. (Not with its
/// underside, which is inside the car.)
/// Done when all of this tick's contacts are known, each with its stick at the same place in the
/// two lists.
fn faces_of_the_lower(
    kin: &CarKin,
    layout: &Layout,
    sticks: &mut Vec<((u8, u32, u8), Stick)>,
    hits: &mut Vec<Hit>,
) {
    debug_assert_eq!(sticks.len(), hits.len());
    let mut keep = vec![true; hits.len()];
    for i in 0..sticks.len() {
        let ((pi, oi, sub), st) = sticks[i];
        if pi as usize != UPPER || st.top {
            continue;
        }
        let ab = match layout.obstacles[oi as usize].shape {
            Shape::Segment { a, b, .. } => (a, b),
            _ => ([0.0; 2], [0.0; 2]),
        };
        let lower = sticks.iter().filter(|e| e.0 .0 == 0 && !e.1.top);
        if let Some((&(_, lead), _)) = other_part(layout, oi, sub, ab, lower) {
            if lead.face == 4 {
                keep[i] = st.face != 5;
                continue;
            }
            let n = kin.pose.rotation.inverse() * hits[i].n;
            let out = [n.x, -n.x, n.z, -n.z, n.y, -n.y][lead.face as usize];
            // (A push exactly along the face, as a box's corner often gives, does not press it.)
            keep[i] = out < -1e-6;
            sticks[i].1.face = lead.face;
            hits[i].face = lead.face as usize;
        }
    }
    let mut kept = keep.iter();
    sticks.retain(|_| *kept.next().unwrap());
    let mut kept = keep.iter();
    hits.retain(|_| *kept.next().unwrap());
}

/// Geometric contacts of the car's pieces with one obstacle (index `oi`). Boxes are
/// their four sides (radius 0), posts and poles zero-length capsules.
#[allow(clippy::too_many_arguments)]
fn obstacle_hits(
    kin: &CarKin,
    geo: &CarGeom,
    layout: &Layout,
    oi: u32,
    ob: &Obstacle,
    car_pos: [f64; 2],
    old: &[((u8, u32, u8), Stick)],
    memory: Memory,
    sticks: &mut Vec<((u8, u32, u8), Stick)>,
    out: &mut Vec<Hit>,
) {
    // Broad phase: a new contact is within the outline's reach of the origin. One in progress
    // is followed as far as the grid lists obstacles (`MAX_REACH`).
    let within = match old.iter().any(|e| e.0 .1 == oi) {
        true => ObstacleGrid::MARGIN,
        false => kin.shape.reach,
    };
    let mut caps: [([f64; 2], [f64; 2], f64); 4] = [([0.0; 2], [0.0; 2], 0.0); 4];
    let (n, y) = match ob.shape {
        Shape::Circle { c, r } => {
            if (c[0] - car_pos[0]).hypot(c[1] - car_pos[1]) > r + within {
                return;
            }
            caps[0] = (c, c, r);
            (1, crate::layout::UNBOUNDED)
        }
        Shape::Segment { a, b, r, y } => {
            if seg_dist(a, b, car_pos).0 > r + within {
                return;
            }
            caps[0] = (a, b, r);
            (1, y)
        }
        // (Its sides in the order of an axis-aligned box's, whose contacts go on in it when it is
        // pushed.)
        Shape::Turned { c, half, turn } => {
            let d = crate::layout::turned_own(c, turn, car_pos);
            if d[0].abs() > half[0] + within || d[1].abs() > half[1] + within {
                return;
            }
            let q = crate::layout::turned_corners(c, half, turn);
            caps = std::array::from_fn(|i| (q[i], q[(i + 1) % 4], 0.0));
            (4, crate::layout::UNBOUNDED)
        }
        Shape::Aabb { c, half } => {
            if (car_pos[0] - c[0]).abs() > half[0] + within
                || (car_pos[1] - c[1]).abs() > half[1] + within
            {
                return;
            }
            let (x0, x1, z0, z1) = (
                c[0] - half[0],
                c[0] + half[0],
                c[1] - half[1],
                c[1] + half[1],
            );
            caps = [
                ([x0, z0], [x1, z0], 0.0),
                ([x1, z0], [x1, z1], 0.0),
                ([x1, z1], [x0, z1], 0.0),
                ([x0, z1], [x0, z0], 0.0),
            ];
            (4, crate::layout::UNBOUNDED)
        }
    };
    let mut pts = Vec::with_capacity(32);
    let mut hull = Vec::with_capacity(16);
    let centre = [geo.centre.x, geo.centre.z];
    for (pi, bx) in geo.boxes[..geo.count].iter().enumerate() {
        // (A wheel corner that is crushed away: what stands behind it meets the line. Under the
        // body nothing does, nor where the body lies on the line: there the corner goes on.)
        let low = structure(pi) != 0
            && (under_the_body(kin, pi, y[1])
                || (old.iter().chain(sticks.iter())).any(|&((p, o, _), st)| {
                    o == oi && (p as usize == pi && st.low || p == 0 && st.top)
                }));
        if !low && left_of_corner(kin, memory.0, pi).is_some_and(|l| l.contains(&0.0)) {
            continue;
        }
        // The part of the piece within the obstacle's height range (none: it passes over
        // or under, e.g. a deck above a valley wall, the top of a retaining wall).
        clip_slab(bx, y, &mut pts);
        if pts.is_empty() {
            continue;
        }
        let ymid = pts.iter().map(|p| p.y).sum::<f64>() / pts.len() as f64;
        // (The body's own, whole: whether it leans on a rail or lies on it is one question.)
        let ycentre = match structure(pi) {
            0 => geo.centre.y,
            _ => bx.iter().map(|p| p.y).sum::<f64>() / 8.0,
        };
        let tall = {
            let (lo, hi) =
                (pts.iter()).fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
            hi - lo
        };
        hull2(&pts, &mut hull);
        for (sub, &(a, b, r)) in caps[..n].iter().enumerate() {
            let key = (pi as u8, oi, sub as u8);
            let stick = old.iter().find(|e| e.0 == key).map(|e| e.1);
            // (Looked up only for a piece that touches the line, and once: it walks the
            // polyline.)
            let hint_once = std::cell::OnceCell::new();
            let hint = || {
                *hint_once.get_or_init(|| {
                    if stick.is_none() && a != b {
                        side_hint(
                            layout,
                            oi,
                            sub as u8,
                            (a, b),
                            old.iter().chain(sticks.iter()),
                        )
                    } else {
                        None
                    }
                })
            };
            let down = || face_of3(kin.pose.rotation.inverse() * -Vector3::y());
            // A body cut in two touches a line as one. (Each part judged for itself, a wall that
            // the car swings round to would press the nose of one and the side of the other,
            // twice the body's strength; and a car lying on her side would catch on the cut,
            // which is no surface of hers.) The part that comes to it second leans on it or lies
            // on it as the first does: on the same line, or on the next of a polyline if that
            // one's top is below the body's centre too. Not on her roof: the bonnet and the roof
            // are two surfaces, one above the other, and each part judges by its own.
            let other = || match &geo.whole {
                Some(_) if structure(pi) == 0 => {
                    let others =
                        (sticks.iter().chain(old)).filter(|e| e.0 .0 as usize == UPPER - pi);
                    other_part(layout, oi, sub as u8, (a, b), others)
                }
                _ => None,
            };
            let first = (stick.is_none() && down() != 4 && geo.over(a, b, r))
                .then(other)
                .flatten()
                .map(|(e, same)| (e.1, same))
                .filter(|(st, same)| {
                    !st.top || st.face < 4 && (*same || y[1].is_finite() && ycentre > y[1])
                })
                .map(|(st, _)| st);
            // A piece whose centre is above the top of a line obstacle (a guard rail, a
            // barrier, a wall or a building side with a top) rests on it if it came down
            // onto it: the top edges are less deep in its lower face than the line is in
            // its side (each beyond the crush of that face and the rail's deflection
            // there; the side that of a contact in progress on the same polyline, if
            // any), and the same piece is not already against the side of the polyline
            // within `HINT_REACH` (a piece cannot be beside a rail and on it a few metres
            // along: it is sliding along it, its box's centre near the top of the beam).
            // The centre is the whole body's for both parts of one that is cut.
            // A tall body (a hatchback's, sills to roof) has its centre near the top of a
            // guard rail's beam, and a little above it on a road that falls towards the
            // rail: its side meeting the beam is a side contact. Another piece's contact
            // does not stop it (a car going over a rail with a wheel still against its
            // side rests its floor on the beam).
            let beside = || {
                a != b
                    && side_hint(
                        layout,
                        oi,
                        sub as u8,
                        (a, b),
                        old.iter()
                            .chain(sticks.iter())
                            .filter(|e| e.0 .0 == pi as u8),
                    )
                    .is_some()
            };
            // (Of a cut body each part judges by its own faces: how deep the line is in the face
            // it would lie on, measured as it is when it does, and in its own side. The upper
            // part's underside is inside the car: there it is the lower part's floor.)
            let under = match (pi, down()) {
                (UPPER, 5) => (0, 5),
                (_, face) => (pi, face),
            };
            let own_side = || capsule_hit(kin, &pts, &hull, ymid, a, b, r, None, &hint, centre);
            // A part that the line does not reach has no contact with it, however deep the line
            // is in the body as a whole: that is the other part's to say.
            let cut = geo.count > UPPER && structure(pi) == 0;
            if cut && stick.or(first).is_none() && own_side().is_none() {
                continue;
            }
            // (The top is as long as the thing: its ends are rounded, `r` beyond a and b. A car that
            // runs into an end meets that round first, before the edges between a and b.)
            let (ea, eb) = beyond_the_ends(a, b, r);
            // (How deep the tops that she lies on already are in the same face: the next one, over a gap
            // or round a bend, she lies on too if it is no deeper.)
            let sunk = || {
                (old.iter().chain(sticks.iter()))
                    .filter(|((p, o, _), st)| {
                        (*p as usize, st.face as usize) == under && st.top && *o != oi
                    })
                    .filter_map(|((_, o, _), _)| {
                        let Shape::Segment { a, b, r, y } =
                            layout.obstacles.get(*o as usize)?.shape
                        else {
                            return None;
                        };
                        let (a, b) = beyond_the_ends(a, b, r);
                        face_line_depth(geo.lying(under.0, under.1), under.1, a, b, r, y[1])
                    })
                    .fold(0.0, |most: f64, (v, ..)| most.max(v))
            };
            let top = match stick.or(first) {
                Some(st) => st.top,
                None => {
                    a != b
                        && y[1].is_finite()
                        && ycentre > y[1]
                        && face_line_depth(geo.lying(under.0, under.1), under.1, ea, eb, r, y[1])
                            .is_none_or(|(v, ..)| {
                                let v = v - memory.0[under.0][under.1].max(sunk());
                                own_side().is_none_or(|(h, _, _, t, st)| {
                                    let q = match ob.kind {
                                        ObstacleKind::Rail => {
                                            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                                            rail_deflection(
                                                memory.1,
                                                ob,
                                                (t * len / RAIL_NODE).round() as usize,
                                            )
                                        }
                                        _ => 0.0,
                                    };
                                    v <= h - q - memory.0[pi][st.face as usize]
                                })
                            })
                        && !beside()
                }
            };
            if top {
                // Resting on (or sliding over) the top of the obstacle: the face that
                // looks down when the contact starts bears on its top edges.
                let face = stick.or(first).map_or_else(down, |st| st.face as usize);
                // (The upper part's underside is inside the car: nothing lies on it.)
                if (pi, face) == (UPPER, 5) {
                    continue;
                }
                let bx = geo.lying(pi, face);
                // (It bears her as far as its round end, once she touches that, where no other piece
                // goes on from it.)
                let round = stick.is_some() || own_side().is_some();
                let on = |a, b| !round || continues_straight(layout, oi, (a, b));
                let bears = (if on(a, b) { a } else { ea }, if on(b, a) { b } else { eb });
                let Some((depth, point, o)) = face_line_depth(bx, face, bears.0, bears.1, r, y[1])
                else {
                    continue;
                };
                sticks.push((
                    key,
                    Stick {
                        side: 0,
                        face: face as u8,
                        end: 0,
                        top: true,
                        dir: [0.0, 1.0, 0.0],
                        low,
                    },
                ));
                out.push(Hit {
                    piece: pi,
                    face,
                    depth,
                    n: -o,
                    point,
                    kind: ob.kind,
                    obstacle: oi,
                    gives: None,
                    tall: (bx[2] - bx[0]).norm(),
                    low,
                });
                continue;
            }
            let Some((depth, nl, point, t, mut st)) =
                capsule_hit(kin, &pts, &hull, ymid, a, b, r, stick, hint, centre)
            else {
                continue;
            };
            // Where the upper part was at the wall first, the lower one begins with its face.
            // (From there on the face is the lower's: `faces_of_the_lower`.)
            if let Some(first) = first.filter(|f| pi == 0 && !f.top && !beside()) {
                st.face = first.face;
            }
            // The end of a segment where the line goes on nearly straight (a rail or wall
            // polyline) is not an end: the next segment's line takes the contact.
            if st.end != 0
                && a != b
                && n == 1
                && continues_straight(layout, oi, if st.end == 1 { (a, b) } else { (b, a) })
            {
                continue;
            }
            st.low = low;
            sticks.push((key, st));
            let gives = match (ob.kind, ob.shape) {
                (ObstacleKind::Rail, Shape::Segment { a, b, .. }) => {
                    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                    Some((t * len / RAIL_NODE).round() as usize)
                }
                _ => None,
            };
            out.push(Hit {
                piece: pi,
                face: st.face as usize,
                depth,
                n: Vector3::new(nl[0], 0.0, nl[1]),
                point,
                kind: ob.kind,
                obstacle: oi,
                gives,
                tall,
                low,
            });
        }
    }
}

/// Raise the deflection of rail obstacle `o` at node `k` to `top`, pushed to `side`
/// (+1 to the left of the piece, -1 to the right: `What::Bend`), and spread the dent along
/// the beam (at most `RAIL_SLOPE`), on into the rail segments joined to its ends: to the
/// same side of the rail, which is the other side of a piece that runs the other way
/// (`rail_joined`). A node keeps the side of the push that last pushed it further.
pub(crate) fn spread_dent(
    layout: &Layout,
    changes: &mut Changes,
    o: u32,
    k: usize,
    top: f64,
    side: f64,
    level: u32,
) {
    let Some(rail) = RailId::of(&layout.obstacles[o as usize]) else {
        return;
    };
    let [a, b] = rail.ends();
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if changes.bend(rail, k, At::Now).abs() >= top {
        return;
    }
    for j in 0..=k.max((len / RAIL_NODE).round() as usize) {
        let y = top - RAIL_SLOPE * RAIL_NODE * (j as f64 - k as f64).abs();
        if y > changes.bend(rail, j, At::Now).abs() {
            changes.put(Id::Node(rail, j as u32), What::Bend(side * y));
        }
    }
    if level > 64 {
        return;
    }
    let kpos = (k as f64 * RAIL_NODE).min(len);
    for (end, dist) in [kpos, len - kpos].into_iter().enumerate() {
        let rest = top - RAIL_SLOPE * dist;
        if rest <= 1e-4 {
            continue;
        }
        for (i, node, same) in rail_joined(layout, o, end) {
            let side = if same { side } else { -side };
            spread_dent(layout, changes, i, node, rest, side, level + 1);
        }
    }
}

/// Smallest x >= x0 with `g(x) <= 0` for a decreasing `g` (bisection; `x0` if `g(x0) <= 0`).
fn solve_down(x0: f64, span: f64, g: impl Fn(f64) -> f64) -> f64 {
    if g(x0) <= 0.0 {
        return x0;
    }
    let (mut lo, mut hi) = (x0, x0 + span.max(1e-6));
    for _ in 0..48 {
        let m = 0.5 * (lo + hi);
        if g(m) > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    hi
}

/// All contacts between the car's pieces and the static obstacles (through the layout's
/// broad-phase grid if it has one, else every obstacle in order), with the crush of the
/// car (in `st`, the car's) and the deflection of guard rails (`changes`, the world's).
///
/// Each contact is the car piece face in series with the obstacle: overlap = permanent
/// crush + permanent rail deflection + elastic part, force = stiffness x elastic part.
/// Crush (per car piece face) and rail deflection (per rail node) are elastic-plastic:
/// they grow while the force their contacts carry would exceed their plateau, so the
/// force follows the plateau while loading and drops along the stiff elastic line when
/// unloading (the energy of the crush is gone). Both are solved together each tick
/// (Gauss-Seidel over the rail nodes and the crush faces, each a monotone 1-D problem;
/// the faces last, so every face ends on or under its plateau: the total elastic normal
/// force of a face is at most its `Plateau::cap`, see `face_force_bound`).
///
/// A parked car (`others`) is pushed with what it pushes: its face is one more structure in series, as a
/// rail's node is, with the plateau of a car's body there, and the speeds are those between the two.
/// `skip`: obstacles left out (a parked car's own, and those that have the contact with it already).
#[allow(clippy::too_many_arguments)]
pub fn resolve_among(
    kin: &CarKin,
    layout: &Layout,
    skip: &[u32],
    others: &mut Others,
    changes: &mut Changes,
    st: &mut ContactState,
    out: &mut Vec<ContactForce>,
) {
    out.clear();
    let car_pos = [kin.pose.translation.x, kin.pose.translation.z];
    let old = std::mem::take(&mut st.sticks);
    if !kin.is_finite() {
        return;
    }
    let geo = CarGeom::of(kin);
    let mut hits = Vec::new();
    // Faces out of contact store nothing.
    let tank0 = std::mem::take(&mut st.tank);
    match &layout.grid {
        Some(g) => {
            for &i in g.query(car_pos[0], car_pos[1]).iter().filter(|i| !skip.contains(i)) {
                obstacle_hits(
                    kin,
                    &geo,
                    layout,
                    i,
                    &layout.obstacles[i as usize],
                    car_pos,
                    &old,
                    (&st.crush, &*changes),
                    &mut st.sticks,
                    &mut hits,
                );
            }
        }
        None => {
            for (i, ob) in layout.obstacles.iter().enumerate().filter(|(i, _)| !skip.contains(&(*i as u32))) {
                obstacle_hits(
                    kin,
                    &geo,
                    layout,
                    i as u32,
                    ob,
                    car_pos,
                    &old,
                    (&st.crush, &*changes),
                    &mut st.sticks,
                    &mut hits,
                );
            }
        }
    }
    if hits.is_empty() {
        return;
    }
    if kin.shape.cut.is_some() {
        faces_of_the_lower(kin, layout, &mut st.sticks, &mut hits);
    }
    // One contact per car corner: at the joint of two segments (or a box's two sides) the
    // same corner is beyond both; keep the deeper.
    let mut keep = vec![true; hits.len()];
    for i in 0..hits.len() {
        for j in 0..hits.len() {
            let (a, b) = (&hits[i], &hits[j]);
            if i != j
                && keep[j]
                && a.piece == b.piece
                && (b.depth > a.depth || (b.depth == a.depth && j < i))
                && a.n.dot(&b.n) > MERGE_COS
                && (a.point - b.point).norm() < MERGE_DIST
            {
                keep[i] = false;
                break;
            }
        }
    }
    let hits: Vec<Hit> = hits
        .into_iter()
        .zip(keep)
        .filter(|h| h.1)
        .map(|h| h.0)
        .collect();

    // A parked car gives way with the face that is pushed.
    let hits: Vec<Hit> = (hits.into_iter())
        .map(|h| match h.kind {
            ObstacleKind::ParkedCar if others.meet(layout, h.obstacle).is_some() => {
                Hit { gives: Some(others.face(h.obstacle, [h.n.x, h.n.z])), ..h }
            }
            _ => h,
        })
        .collect();

    // Unknowns: crush per (piece, face), deflection per rail node or parked car's face.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut nodes: Vec<(u32, usize)> = Vec::new();
    let mut gi = Vec::with_capacity(hits.len());
    let mut bi = Vec::with_capacity(hits.len());
    // The rail's node that a contact presses: of a cut body's upper part that of the lower's
    // contact beside it, if there is one. (Two parts that lean on the beam a hand's breadth apart
    // may be nearest to two nodes, and the beam would hold them with the strength of both.)
    let node = |h: &Hit| {
        let k = h.gives?;
        let rail = layout.obstacles[h.obstacle as usize].kind == ObstacleKind::Rail;
        let near = (hits.iter())
            .filter(|l| rail && h.piece == UPPER && (l.piece, l.face, l.obstacle) == (0, h.face, h.obstacle))
            .filter_map(|l| l.gives.filter(|l| l.abs_diff(k) <= 1))
            .min_by_key(|l| l.abs_diff(k));
        Some((h.obstacle, near.unwrap_or(k)))
    };
    for h in &hits {
        let g = (h.piece, h.face);
        gi.push(groups.iter().position(|x| *x == g).unwrap_or_else(|| {
            groups.push(g);
            groups.len() - 1
        }));
        bi.push(node(h).map(|b| {
            nodes.iter().position(|x| *x == b).unwrap_or_else(|| {
                nodes.push(b);
                nodes.len() - 1
            })
        }));
    }
    let c0: Vec<f64> = groups.iter().map(|&(p, f)| st.crush[p][f]).collect();
    let is_car = |o: u32| layout.obstacles[o as usize].kind == ObstacleKind::ParkedCar;
    let q0: Vec<f64> = nodes
        .iter()
        .map(|&(o, k)| match is_car(o) {
            true => others.crush(o, k),
            false => rail_deflection(changes, &layout.obstacles[o as usize], k),
        })
        .collect();
    let give: Vec<&Plateau> = nodes
        .iter()
        .map(|&(o, k)| if is_car(o) { car_plateau(0, k) } else { &RAIL })
        .collect();
    let k_rail = K_CAR * K_RAIL / (K_CAR + K_RAIL);
    let stiff: Vec<f64> = bi
        .iter()
        .map(|b| match b {
            Some(b) if is_car(nodes[*b].0) => 0.5 * K_CAR,
            Some(_) => k_rail,
            None => K_CAR,
        })
        .collect();
    let (mut c, mut q) = (c0.clone(), q0.clone());
    // (What was left of a wheel corner as the tick began; its own face goes on from there.)
    let left: Vec<_> = (groups.iter())
        .map(|&(p, _)| left_of_corner(kin, &st.crush, p))
        .collect();
    let qof = |q: &[f64], i: usize| bi[i].map_or(0.0, |b| q[b]);
    for _sweep in 0..12 {
        // (A rail feels what the car does: of the body's two parts, their shared push.)
        let share = match nodes.is_empty() {
            true => vec![1.0; groups.len()],
            false => {
                let e = |i: usize| (hits[i].depth - c[gi[i]] - qof(&q, i)).max(0.0);
                let pressed: Vec<_> = (0..hits.len())
                    .map(|i| (gi[i], stiff[i] * e(i), hits[i].tall))
                    .collect();
                body_share(&groups, &pressed)
            }
        };
        for b in 0..nodes.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| bi[i] == Some(b)).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - c[gi[i]] - q0[b])
                .fold(0.0, f64::max);
            q[b] = solve_down(q0[b], span, |x| {
                mine.iter()
                    .map(|&i| share[gi[i]] * stiff[i] * (hits[i].depth - c[gi[i]] - x).max(0.0))
                    .sum::<f64>()
                    - give[b].force(x)
            });
        }
        for g in 0..groups.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| gi[i] == g).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - qof(&q, i) - c0[g])
                .fold(0.0, f64::max);
            let face = groups[g].1;
            let plateau = car_plateau(groups[g].0, face);
            // (On a low thing a corner keeps its strength: nothing else holds that.)
            let low = mine.iter().any(|&i| hits[i].low);
            let strength = |x: f64| {
                left[g].filter(|_| !low).map_or(1.0, |mut l| {
                    let axis = [0, 2, 1][face / 2];
                    l[axis] = (l[axis] - (x - c0[g])).max(0.0);
                    corner_strength(l, kin.soft)
                })
            };
            c[g] = solve_down(c0[g], span, |x| {
                mine.iter()
                    .map(|&i| stiff[i] * (hits[i].depth - qof(&q, i) - x).max(0.0))
                    .sum::<f64>()
                    - plateau.force(x) * strength(x)
            });
        }
        if nodes.is_empty() {
            break;
        }
    }
    // Commit: crush and rail deflection are permanent; a rail dent spreads along the beam.
    for (g, &(p, f)) in groups.iter().enumerate() {
        st.crush[p][f] = c[g];
    }
    // What stands above the lower part goes with it: where a side is pushed in farther than the
    // upper part stands back from it, the upper part's is pushed in as far. (So a rail that has
    // pressed in the flank does not leave the cabin standing out over it. That it goes in by as
    // much, and along the whole side, is assumed; the distance is the model's.)
    if let Some(cut) = kin.shape.cut {
        let back = [
            cut.low.1 - cut.high.1,
            cut.high.0 - cut.low.0,
            cut.low.3 - cut.high.3,
            cut.high.2 - cut.low.2,
        ];
        for (f, back) in back.into_iter().enumerate() {
            st.crush[UPPER][f] = st.crush[UPPER][f].max(st.crush[0][f] - back.max(0.0));
        }
    }
    for (b, &(o, k)) in nodes.iter().enumerate() {
        if is_car(o) {
            others.press(o, k, q[b]);
            continue;
        }
        // The side the node is pushed to: the way its deepest contact pushes the rail,
        // against the contact's normal (the first of the deepest; for the picture only).
        let side = (0..hits.len())
            .filter(|&i| bi[i] == Some(b))
            .reduce(|x, y| if hits[y].depth > hits[x].depth { y } else { x })
            .map_or(1.0, |i| {
                let Shape::Segment { a, b, .. } = layout.obstacles[o as usize].shape else {
                    return 1.0;
                };
                let left = rail_left(a, b);
                if -(hits[i].n.x * left[0] + hits[i].n.z * left[1]) >= 0.0 {
                    1.0
                } else {
                    -1.0
                }
            });
        spread_dent(layout, changes, o, k, q[b], side, 0);
    }
    let first = out.len();
    let (mut group_of, mut pressed) = (Vec::new(), Vec::new());
    for (i, h) in hits.iter().enumerate() {
        let e = h.depth - c[gi[i]] - qof(&q, i);
        if e <= 0.0 {
            continue;
        }
        let f_el = stiff[i] * e;
        let mut v = kin.point_velocity(&h.point);
        if h.kind == ObstacleKind::ParkedCar {
            v -= others.speed(h.obstacle, &h.point);
        }
        let approach = -v.dot(&h.n);
        let fn_ = (f_el + C_CONTACT * approach).clamp(0.0, (1.0 + DAMP_CAP) * f_el);
        // Friction against the sliding over the obstacle's face (any direction in it).
        let vn = v.dot(&h.n);
        let vt = v - h.n * vn;
        let vt_len = vt.norm();
        let ft = if vt_len > 1e-6 {
            -vt / vt_len * (friction(h.kind) * fn_).min(CT_CONTACT * vt_len)
        } else {
            Vector3::zeros()
        };
        out.push(ContactForce {
            point: h.point,
            force: h.n * fn_ + ft,
            depth: e,
            crush: c[gi[i]],
            deflection: if h.kind == ObstacleKind::Rail { qof(&q, i) } else { 0.0 },
            piece: h.piece as u8,
            face: h.face as u8,
            obstacle: h.obstacle,
        });
        group_of.push((gi[i], 0.5 * stiff[i] * e * e, h.n * fn_, ft, v));
        pressed.push((gi[i], fn_, h.tall));
    }
    // The body's two parts pressed on one side: one push, shared between them.
    let share = body_share(&groups, &pressed);
    for (k, x) in out[first..].iter_mut().zip(&mut group_of) {
        if share[x.0] != 1.0 {
            // (And of the elastic energy: what gives half the force has half the spring.)
            x.1 *= share[x.0];
            x.2 *= share[x.0];
            x.3 *= share[x.0];
            k.force = x.2 + x.3;
        }
    }
    // Passivity. An elastic-plastic contact gives back at most the elastic energy it took
    // in. The geometry above is approximate where a box slides over an edge (the deepest
    // point then moves over the car faster than the car moves, so the depth stops
    // following the car's motion there) or a contact appears or changes face already
    // deep, and the normal force could then push on a car moving away from it for as
    // long as the overlap lasts. Each face keeps an account of the work its normal force
    // has taken from the car (power at the start of the tick, force held over it), never
    // more than the elastic energy stored now (the rest went into crush), and gives back
    // no more than that: where it would overdraw, the normal force (and the friction
    // with it) is scaled down.
    for (g, &(p, f)) in groups.iter().enumerate() {
        let stored: f64 = group_of.iter().filter(|x| x.0 == g).map(|x| x.1).sum();
        let p_n: f64 = group_of
            .iter()
            .filter(|x| x.0 == g)
            .map(|x| x.2.dot(&x.4))
            .sum();
        let mut tank = tank0[p][f];
        if p_n <= 0.0 {
            tank += -p_n * TICK;
        } else {
            let scale = (tank / TICK / p_n).clamp(0.0, 1.0);
            if scale < 1.0 {
                for (k, x) in out[first..].iter_mut().zip(&group_of) {
                    if x.0 == g {
                        k.force = (x.2 + x.3) * scale;
                    }
                }
            }
            tank -= p_n * scale * TICK;
        }
        st.tank[p][f] = tank.clamp(0.0, stored);
    }
}

/// What each (piece, face) of `groups` puts on the car of the force its own crush gives it, as a
/// factor: 1, but where the body is cut and both its parts are pressed on the same side. The
/// strength of that side is the whole body's (`car_plateau`), so the two together push with the
/// larger of their two forces, never with the sum: a flat wall pushes a cut body as hard as one
/// box. Each has its part of it by its own force times the height over which it is pressed (as
/// a pressure on both would share it), so the push goes over from one part to the other without
/// a step when the car leans, and a flat wall that presses both alike acts at the middle of the
/// whole. `pressed`: each contact's group, normal force and height (`Hit::tall`).
fn body_share(groups: &[(usize, usize)], pressed: &[(usize, f64, f64)]) -> Vec<f64> {
    let mut share = vec![1.0; groups.len()];
    for (h, &(p, face)) in groups.iter().enumerate() {
        let low = groups.iter().position(|&x| x == (0, face));
        let (true, Some(l)) = (p == UPPER, low) else {
            continue;
        };
        // (Each part's force, and the same times its height.)
        let sum = |g| {
            (pressed.iter().filter(|x| x.0 == g))
                .fold((0.0, 0.0), |s, x| (s.0 + x.1, s.1 + x.1 * x.2))
        };
        let [(fl, al), (fh, ah)] = [l, h].map(sum);
        if fl <= 0.0 || fh <= 0.0 || al + ah <= 0.0 {
            continue;
        }
        let most = fl.max(fh);
        share[l] = most * al / fl / (al + ah);
        share[h] = most * ah / fh / (al + ah);
    }
    share
}

/// A parked car at `kin`, obstacle `me`, is pressed in by as much as it stands in the things round it,
/// so that they do not push it as it is met.
pub fn settle_into(kin: &CarKin, layout: &Layout, me: u32, st: &mut ContactState) {
    let (geo, at) = (CarGeom::of(kin), [kin.pose.translation.x, kin.pose.translation.z]);
    let near: Vec<u32> = match &layout.grid {
        Some(g) => g.query(at[0], at[1]).to_vec(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    let (mut hits, none) = (Vec::new(), Changes::default());
    for i in near.into_iter().filter(|i| *i != me) {
        let ob = &layout.obstacles[i as usize];
        obstacle_hits(kin, &geo, layout, i, ob, at, &[], (&st.crush, &none), &mut st.sticks, &mut hits);
    }
    for h in hits {
        let c = &mut st.crush[h.piece][h.face];
        *c = c.max(h.depth);
    }
}

/// Simulation tick the contact forces are held over [s] (`sim::DT`).
const TICK: f64 = crate::sim::DT;

/// `resolve_among` where no parked car can be pushed.
#[cfg(test)]
pub fn resolve(kin: &CarKin, layout: &Layout, changes: &mut Changes, st: &mut ContactState, out: &mut Vec<ContactForce>) {
    let terrain = m7_physics::Flat { height: 0.0, mu_scale: 1.0 };
    let mut others = Others { pushed: &mut Default::default(), world: None, terrain: &terrain };
    resolve_among(kin, layout, &[], &mut others, changes, st, out)
}

/// `resolve` for a new car against new rails (no memory): tests and one-off queries.
#[cfg(test)]
pub fn static_contacts(kin: &CarKin, layout: &Layout, out: &mut Vec<ContactForce>) {
    resolve(
        kin,
        layout,
        &mut Changes::default(),
        &mut ContactState::default(),
        out,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::UNBOUNDED;
    use m7_physics::nalgebra::UnitQuaternion;

    fn car_at_origin() -> Car {
        let mut car = crate::sim_car::built(crate::cars::CarKind::Scheggia.params());
        car.reset(Vector3::new(0.0, 0.0, 0.0), 0.0);
        car
    }

    #[test]
    fn guard_rail_segment_pushes_the_car_away() {
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        // A rail across the nose (its face at x = 1.53), and one along the right side.
        for (a, b, dir) in [
            ([1.65, -3.0], [1.65, 3.0], [-1.0, 0.0]),
            ([-3.0, 0.85], [3.0, 0.85], [0.0, -1.0]),
        ] {
            let layout = Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a,
                        b,
                        r: 0.12,
                        y: UNBOUNDED,
                    },
                    kind: ObstacleKind::Rail,
                }],
                ..Default::default()
            };
            static_contacts(&kin, &layout, &mut out);
            assert!(!out.is_empty(), "no contact with the rail {a:?}-{b:?}");
            let f: Vector3<f64> = out.iter().map(|c| c.force).sum();
            assert!(
                f.x * dir[0] + f.z * dir[1] > 0.0,
                "rail {a:?}-{b:?} pulls the car in: {f:?}"
            );
            assert!(f.y.abs() < 1e-9, "horizontal only");
        }
        // Far away: nothing.
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [10.0, -3.0],
                    b: [10.0, 3.0],
                    r: 0.12,
                    y: UNBOUNDED,
                },
                kind: ObstacleKind::Rail,
            }],
            ..Default::default()
        };
        static_contacts(&kin, &layout, &mut out);
        assert!(out.is_empty());
    }

    /// A segment across the car's nose (x = 1.65) with a height range.
    fn nose_wall(y: [f64; 2]) -> Layout {
        Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [1.65, -3.0],
                    b: [1.65, 3.0],
                    r: 0.12,
                    y,
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn segments_only_touch_within_their_height_range() {
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        // (Under the deck edge below.)
        let heights = kin.shape.piece_y;
        let there = |&(lo, hi): &(f64, f64)| lo >= 0.0 && hi > lo && hi < 5.0;
        assert!(heights.iter().all(there), "piece heights {heights:?}");
        // A wall in the valley 8-10 m below a deck the car is on: not touched.
        static_contacts(&kin, &nose_wall([-10.0, -8.0]), &mut out);
        assert!(out.is_empty(), "wall below the deck touched");
        // A parapet / wall at the car's level: touched.
        static_contacts(&kin, &nose_wall([0.0, 1.0]), &mut out);
        assert!(!out.is_empty());
        // Something well above (a bridge deck edge over the road): not touched.
        static_contacts(&kin, &nose_wall([5.0, 6.0]), &mut out);
        assert!(out.is_empty());
    }

    /// La Scheggia's five pieces, her body cut at 0.7 m into two boxes with these plans. (Made up;
    /// not the file's cut.)
    fn cut_at_07(low: (f64, f64, f64, f64), high: (f64, f64, f64, f64)) -> [&'static CarShape; 2] {
        let whole = crate::cars::CarKind::Scheggia.shape();
        let shape = |cut| -> &'static CarShape { Box::leak(Box::new(CarShape { cut, ..*whole })) };
        [None, Some(Cut { y: 0.7, low, high })].map(shape)
    }

    /// The car `x` ahead, `z` to the right and leaning by `roll`, at rest.
    fn standing(shape: &'static CarShape, x: f64, z: f64, roll: f64) -> CarKin<'static> {
        // (Built once: a car's frame is solved when it is made.)
        static CAR: std::sync::OnceLock<Car> = std::sync::OnceLock::new();
        let mut kin = CarKin::with_shape(CAR.get_or_init(car_at_origin), shape);
        kin.pose = Isometry3::new(Vector3::new(x, 0.0, z), Vector3::x() * roll);
        (kin.v, kin.w) = (Vector3::zeros(), Vector3::zeros());
        kin
    }

    fn body_force(out: &[ContactForce]) -> (Vector3<f64>, f64) {
        let body = || out.iter().filter(|c| structure(c.piece as usize) == 0);
        let f: Vector3<f64> = body().map(|c| c.force).sum();
        let at = body().map(|c| c.force.norm() * c.point.y).sum::<f64>();
        (f, at / body().map(|c| c.force.norm()).sum::<f64>())
    }

    /// A wall as high as the car, pressed 0.6 m into the nose and into the side and let go: a body
    /// cut into two boxes that are flush takes the force of the one box, at its height, all
    /// along; and one whose upper part stands back takes no more.
    #[test]
    fn a_flat_wall_pushes_a_cut_body_as_hard_as_a_whole_one() {
        let b = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (b.0, b.1, b.2, b.3);
        let back = (b.0 + 0.4, b.1 - 0.3, b.2 + 0.1, b.3 - 0.1);
        for high in [plan, back] {
            let [whole, cut] = cut_at_07(plan, high);
            for nose in [true, false] {
                let layout = Layout {
                    obstacles: vec![Obstacle {
                        shape: Shape::Segment {
                            a: if nose { [3.0, -5.0] } else { [-5.0, 3.0] },
                            b: if nose { [3.0, 5.0] } else { [5.0, 3.0] },
                            r: 0.0,
                            y: [0.0, 2.0],
                        },
                        kind: ObstacleKind::Wall,
                    }],
                    ..Default::default()
                };
                let mut st = [ContactState::default(), ContactState::default()];
                let (mut most, mut both, mut given) = (0.0f64, 0, [0.0f64; 2]);
                for k in 0..1400 {
                    // (1 mm a tick in, 0.1 mm back.)
                    let d = if k < 600 {
                        k as f64
                    } else {
                        600.0 - 0.1 * (k - 600) as f64
                    } * 1e-3;
                    let (x, z) = if nose {
                        (3.0 - b.1 + d, 0.0)
                    } else {
                        (0.0, 3.0 - b.3 + d)
                    };
                    let [(f, y), (g, z)] = [(whole, 0), (cut, 1)].map(|(shape, i)| {
                        let mut kin = standing(shape, x, z, 0.0);
                        let v = if k < 600 { 1.0 } else { -0.1 };
                        kin.v = Vector3::new(
                            if nose { v } else { 0.0 },
                            0.0,
                            if nose { 0.0 } else { v },
                        );
                        let mut out = Vec::new();
                        resolve(&kin, &layout, &mut Changes::default(), &mut st[i], &mut out);
                        both += out.iter().filter(|c| c.piece as usize == UPPER).count();
                        body_force(&out)
                    });
                    let near = |a: f64, b: f64, off: f64| {
                        (a - b).abs() < off || (a.is_nan() && b.is_nan())
                    };
                    // (Let go, the part that stands back is free first, and what it had taken
                    // of the spring is lost: a little less then, never more.)
                    let (f, g) = (f.norm(), g.norm());
                    let same = near(f, g, 1e-3) || (high == back && k >= 600 && g < f);
                    if k >= 600 {
                        given = [given[0] + f * 1e-4, given[1] + g * 1e-4];
                    }
                    assert!(same, "nose {nose}, {k}: {f} {g} N");
                    most = most.max(f);
                    if high == plan {
                        assert!(near(y, z, 1e-6), "{nose} {k}: at {y}, {z}");
                    }
                }
                assert!(most > 100e3 && both > 100, "{most} {both}");
                eprintln!("nose {nose}: given back {given:.0?} J");
                assert!(given[1] > 0.8 * given[0], "{given:?} J");
            }
        }
    }

    /// A pole meets the bonnet at the middle of the lower box, not of the whole body.
    #[test]
    fn a_pole_at_the_bonnet_pushes_the_lower_box_alone() {
        let b = crate::cars::CarKind::Scheggia.shape();
        let (p, lo) = (b.pieces[0], b.piece_y[0].0);
        let [whole, cut] = cut_at_07((p.0, p.1, p.2, p.3), (-1.0, 0.3, p.2, p.3));
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Circle {
                    c: [p.1 + 0.05, 0.0],
                    r: 0.1,
                },
                kind: ObstacleKind::Pole,
            }],
            ..Default::default()
        };
        let y = [whole, cut].map(|s| {
            let mut out = Vec::new();
            static_contacts(&standing(s, 0.0, 0.0, 0.0), &layout, &mut out);
            assert_eq!(out.len(), 1);
            body_force(&out).1
        });
        assert!((y[0] - 0.5 * (lo + b.piece_y[0].1)).abs() < 1e-9, "{y:?}");
        assert!((y[1] - 0.5 * (lo + 0.7)).abs() < 1e-9, "{y:?}");
    }

    /// The car leaning against a wall, from her sills over to her roof and back, a hundredth of a
    /// degree a tick and always as deep: the push goes from one box to the other with no larger step in
    /// its force or its height than one box has from edge to edge, and each has its turn alone.
    #[test]
    fn a_leaning_car_goes_from_one_box_to_the_other_without_a_step() {
        let p = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (p.0, p.1, p.2, p.3);
        let shapes = cut_at_07(plan, plan);
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [-5.0, 3.0],
                    b: [5.0, 3.0],
                    r: 0.0,
                    y: [-1.0, 3.0],
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        };
        // How far the body reaches to the right of the origin at a roll.
        let reach = |kin: &CarKin| {
            let all = piece_box(kin, 0).map(|c| c.z);
            all.into_iter().fold(f64::MIN, f64::max)
        };
        let [whole, cut] = shapes.map(|shape| {
            let mut st = ContactState::default();
            let (mut last, mut alone, mut step) = (None::<(f64, f64)>, [0; 2], (0.0f64, 0.0f64));
            for k in 0..8000 {
                let deg = 0.01 * f64::from(if k < 4000 { k - 2000 } else { 6000 - k });
                let at = |z| standing(shape, 0.0, z, deg.to_radians());
                let kin = at(3.0 + 0.004 - reach(&at(0.0)));
                let mut out = Vec::new();
                resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
                let (f, y) = body_force(&out);
                let has = |p: usize| out.iter().any(|c| c.piece as usize == p);
                alone[0] += usize::from(has(0) && !has(UPPER));
                alone[1] += usize::from(has(UPPER) && !has(0));
                if let Some((f0, y0)) = last {
                    step = (
                        step.0.max((f.norm() - f0).abs()),
                        step.1.max((y - y0).abs()),
                    );
                }
                last = Some((f.norm(), y));
            }
            eprintln!(
                "alone {alone:?} ticks, largest step {:.0} N, {:.4} m",
                step.0, step.1
            );
            (alone, step)
        });
        assert!(cut.0[0] > 500 && cut.0[1] > 500, "{cut:?}");
        // (The push of the one box goes over from its sills to its roof as she passes upright.)
        assert!(
            cut.1 .0 < 1.0 && cut.1 .1 <= 1.05 * whole.1 .1,
            "{cut:?}, {whole:?}"
        );
    }

    /// The second half of an oblique hit: she meets a wall with her nose's corner and swings round
    /// till she lies along it. Her upper part comes to it last and by its side; what the wall gives
    /// is still what it gives one box, not the nose of one part and the side of the other.
    #[test]
    fn a_car_that_swings_round_to_a_wall_meets_it_as_one_body() {
        let p = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (p.0, p.1, p.2, p.3);
        let shapes = cut_at_07(plan, (-1.13, 0.35, p.2 + 0.03, p.3 - 0.03));
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [-9.0, 3.0],
                    b: [9.0, 3.0],
                    r: 0.0,
                    y: [0.0, 2.0],
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        };
        for sign in [1.0, -1.0] {
            let mut st = [ContactState::default(), ContactState::default()];
            let mut upper = 0;
            for k in 0..=4500 {
                // (From 45 degrees to the wall to lying along it, 0.30 to 0.36 m deep.)
                let part = f64::from(k) / 4500.0;
                let turn = -sign * (1.0 - part) * std::f64::consts::FRAC_PI_4
                    + if sign < 0.0 {
                        std::f64::consts::PI
                    } else {
                        0.0
                    };
                let [f, g] = [0, 1].map(|i| {
                    let mut kin = standing(shapes[i], 0.0, 0.0, 0.0);
                    kin.pose.rotation = UnitQuaternion::from_axis_angle(&Vector3::y_axis(), turn);
                    let far = piece_box(&kin, 0)
                        .map(|c| c.z)
                        .into_iter()
                        .fold(f64::MIN, f64::max);
                    kin.pose.translation.z = 3.0 - far + 0.30 + 0.06 * part;
                    let mut out = Vec::new();
                    resolve(&kin, &layout, &mut Changes::default(), &mut st[i], &mut out);
                    upper += out.iter().filter(|c| c.piece as usize == UPPER).count();
                    body_force(&out).0.norm()
                });
                assert!((f - g).abs() < 1e-3, "{sign} {k}: {f} {g} N");
            }
            assert!(upper > 300, "{upper}");
        }
    }

    /// The same along a wall of short pieces, slid on along it as she swings round and after: on
    /// every piece the body is judged anew, as one box is, and both parts with it.
    #[test]
    fn a_cut_body_slides_along_a_wall_of_pieces_as_one_box() {
        let p = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (p.0, p.1, p.2, p.3);
        let shapes = cut_at_07(plan, (-1.13, 0.35, p.2 + 0.03, p.3 - 0.03));
        for piece in [1.0, 3.0, 4.0] {
            let layout = Layout {
                obstacles: (-10..20)
                    .map(|k| Obstacle {
                        shape: Shape::Segment {
                            a: [f64::from(k) * piece, 3.0],
                            b: [f64::from(k + 1) * piece, 3.0],
                            r: 0.0,
                            y: [0.0, 2.0],
                        },
                        kind: ObstacleKind::Wall,
                    })
                    .collect(),
                ..Default::default()
            };
            let mut st = [ContactState::default(), ContactState::default()];
            let mut force = [Vec::new(), Vec::new()];
            for k in 0..=12_000 {
                let part = f64::from(k) / 12_000.0;
                let turn = -(1.0 - 8.0 * part).max(0.0) * std::f64::consts::FRAC_PI_4;
                for i in 0..2 {
                    let mut kin = standing(shapes[i], 0.0, 0.0, 0.0);
                    kin.pose.rotation = UnitQuaternion::from_axis_angle(&Vector3::y_axis(), turn);
                    let far = piece_box(&kin, 0)
                        .map(|c| c.z)
                        .into_iter()
                        .fold(f64::MIN, f64::max);
                    kin.pose.translation.z = 3.0 - far + 0.30 + 0.10 * part;
                    kin.pose.translation.x = 12.0 * part;
                    let mut out = Vec::new();
                    resolve(&kin, &layout, &mut Changes::default(), &mut st[i], &mut out);
                    force[i].push(body_force(&out).0.norm());
                    // (Whatever presses the upper part presses the lower on the same face.)
                    let faces = |piece: usize| {
                        let on = out.iter().filter(move |c| c.piece as usize == piece);
                        on.map(|c| c.face).collect::<Vec<_>>()
                    };
                    let low = faces(0);
                    let same = low.is_empty() || faces(UPPER).iter().all(|f| low.contains(f));
                    assert!(same, "{piece} m, {k}: {out:?}");
                }
            }
            let mean = |f: &[f64]| f.iter().sum::<f64>() / f.len() as f64;
            let most = |f: &[f64]| f.iter().copied().fold(0.0, f64::max);
            let all = [0, 1].map(|i| [mean(&force[i]), most(&force[i])]);
            eprintln!(
                "pieces of {piece} m, mean and largest: one {:.0?}, cut {:.0?} N",
                all[0], all[1]
            );
            assert!(
                (all[0][0] - all[1][0]).abs() < 0.01 * all[0][0] && all[1][1] < 1.001 * all[0][1],
                "{piece} m: {all:?}"
            );
        }
    }

    /// Whatever way she comes to a rail, a barrier or its end: a body cut into two boxes of one
    /// plan is the one box, so the wall takes her at once as it takes that, by the same face and
    /// as hard. (Judged by the lower box alone, she lay on a rail's end 0.6 m deep at the first
    /// touch, and it let her through.)
    #[test]
    fn a_cut_body_leans_or_lies_as_one_box_does() {
        let p = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (p.0, p.1, p.2, p.3);
        let shapes = cut_at_07(plan, plan);
        let (mut lean, mut lie, mut runs, mut differ) = (0, 0, 0, Vec::new());
        for kind in [ObstacleKind::Rail, ObstacleKind::Barrier] {
            let layout = Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a: [-9.0, 0.0],
                        b: [0.3, 0.0],
                        r: 0.12,
                        y: if kind == ObstacleKind::Rail {
                            crate::layout::RAIL_BEAM
                        } else {
                            [0.0, 0.8]
                        },
                    },
                    kind,
                }],
                ..Default::default()
            };
            for (yaw, roll, up, side) in (0..4).flat_map(|yaw| {
                (-9..=9).flat_map(move |roll| {
                    (0..12).flat_map(move |up| {
                        [-1.0, 1.0]
                            .map(|side| (f64::from(yaw), f64::from(roll), f64::from(up), side))
                    })
                })
            }) {
                let mut st = [ContactState::default(), ContactState::default()];
                // (Towards the line at 9 m/s, 60 ms from the first touch on.)
                let (mut since, mut sum) = (0, [0.0f64; 2]);
                for k in 0..500 {
                    let hits = [0, 1].map(|i| {
                        let mut kin = standing(shapes[i], 0.0, 0.0, 0.0);
                        kin.pose.rotation =
                            UnitQuaternion::from_axis_angle(&Vector3::y_axis(), yaw * 0.4)
                                * UnitQuaternion::from_axis_angle(&Vector3::x_axis(), roll * 0.17);
                        kin.pose.translation.y = 0.1 * up;
                        kin.pose.translation.z = side * (2.6 - 0.009 * f64::from(k));
                        kin.v = Vector3::new(0.0, 0.0, -9.0 * side);
                        let mut out = Vec::new();
                        resolve(&kin, &layout, &mut Changes::default(), &mut st[i], &mut out);
                        let (one, two) = (body_force(&out).0, st[i].sticks.iter());
                        let mut two: Vec<_> = two
                            .filter(|e| structure(e.0 .0 as usize) == 0)
                            .map(|e| (e.1.top, e.1.face))
                            .collect();
                        two.sort_unstable();
                        two.dedup();
                        (one, two)
                    });
                    let [(f, on), (g, cut)] = &hits;
                    since += usize::from(!on.is_empty() || !cut.is_empty());
                    if since > 60 {
                        break;
                    }
                    lean += usize::from(on.iter().any(|t| !t.0));
                    lie += usize::from(on.iter().any(|t| t.0));
                    let what = format!("{kind:?} yaw {yaw} roll {roll} up {up} side {side} {k}");
                    assert_eq!(on, cut, "{what}");
                    sum = [sum[0] + f.norm() * 1e-3, sum[1] + g.norm() * 1e-3];
                }
                runs += 1;
                if (sum[0] - sum[1]).abs() > 0.05 * sum[0].max(500.0) {
                    differ.push(format!(
                        "{:.2} {sum:.0?} N s {kind:?} yaw {yaw} roll {roll} up {up} side {side}",
                        sum[1] / sum[0]
                    ));
                }
            }
        }
        eprintln!(
            "leaning {lean}, lying {lie} ticks; {} of {runs} differ",
            differ.len()
        );
        assert!(lean > 10_000 && lie > 1_000, "{lean} {lie}");
        // (The push of 60 ms within a twentieth, but for the few where the body and a wheel beside
        // it are nearest to two nodes of the beam with the one and to the same with the other.)
        assert!(differ.len() * 100 < runs, "{differ:#?}");
    }

    /// Every car, whatever way she lies in the air or on the ground, comes to low walls and rails
    /// sideways or from above. Nothing should be found deep inside her that was not there a tick
    /// before. With one box that happens in 5 to 25 of 1500 ways, most of them on a side or a
    /// roof (a line that changes from one face to another); cut in two, a body does it in up to
    /// 19 ways more, and by at most 4 cm deeper. (The limits are bands round that.)
    ///
    /// A known fault, la Briciola's: 10 cm deeper (`KNOWN`). On her side against a wall, driven on through it, her cabin's box
    /// meets the wall when the box below it is already 0.38 m in: 0.711 m at once, with the force at the face's own cap, 6 kN. La Piera
    /// and la Peperina do the same there, at 0.34 and 0.45 m, less than their deepest way with one box. The cure is the contact's.
    #[test]
    fn nothing_begins_deep_in_a_body() {
        // The car's key and the deepest she may begin [m], just above what she does.
        const KNOWN: [(&str, f64); 1] = [("briciola", 0.72)];
        for kind in crate::cars::CarKind::ALL {
            let [one, cut] = [true, false].map(|one| {
                let mut shape = kind.shape().clone();
                if one {
                    shape.cut = None;
                }
                let shape: &'static CarShape = Box::leak(Box::new(shape));
                (0..1500)
                    .map(|n| begins_deep(shape, n))
                    .filter(|d| *d > 0.05)
                    .fold((0, 0.0f64), |(n, most), d| (n + 1, most.max(d)))
            });
            eprintln!("{}: one box {one:.3?}, cut {cut:.3?}", kind.key());
            assert!(cut.0 <= one.0 + 30, "{kind:?}: {one:?} {cut:?}");
            let most = KNOWN.iter().find(|k| k.0 == kind.key()).map_or(one.1 + 0.05, |k| k.1);
            assert!(cut.1 <= most, "{kind:?}: {one:?} {cut:?}");
        }
    }

    /// Every car slides along a rail past its end, turning, leaning and pitching: what presses the
    /// upper part of the body presses its face inwards. (At the rail's end the cabin was once
    /// pushed forwards and to the right, on its right side.)
    #[test]
    fn a_cabin_is_only_pressed_inwards() {
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [-9.0, 0.0],
                    b: [0.0, 0.0],
                    r: 0.12,
                    y: [0.4, 1.2],
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        };
        let mut seen = 0;
        for kind in crate::cars::CarKind::ALL {
            let shape = kind.shape();
            let Some(cut) = shape.cut else { continue };
            for n in 0..240 {
                let at = |k: u32, m: u32| f64::from(n / k % m) / f64::from(m - 1);
                let (deep, turn, roll, pitch) = (at(1, 4), at(4, 5), at(20, 4), at(80, 3));
                let mut st = ContactState::default();
                for k in 0..400 {
                    let t = f64::from(k) / 400.0;
                    let mut kin = standing(shape, -3.0 + 6.0 * t, 0.0, 0.0);
                    kin.pose.rotation =
                        UnitQuaternion::from_axis_angle(&Vector3::y_axis(), (turn - 0.5) * 1.6 * t)
                            * UnitQuaternion::from_axis_angle(
                                &Vector3::z_axis(),
                                (pitch - 0.5) * 0.4,
                            )
                            * UnitQuaternion::from_axis_angle(
                                &Vector3::x_axis(),
                                (roll - 0.5) * 0.5,
                            );
                    kin.pose.translation.z = -0.12 - cut.low.3 + 0.05 + 0.3 * deep;
                    let mut out = Vec::new();
                    resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
                    for c in out.iter().filter(|c| c.piece as usize == UPPER) {
                        let f = kin.pose.rotation.inverse() * c.force;
                        let out = [f.x, -f.x, f.z, -f.z, f.y, -f.y][c.face as usize];
                        assert!(out < 0.0, "{kind:?} {n} {k}: {out:.0} N out of {c:?}");
                        seen += 1;
                    }
                }
            }
        }
        assert!(seen > 1000, "{seen}");
    }

    /// A rail presses in a body's side below the cut: what stands above goes in with it, so a
    /// tall post that then stands at the crushed side meets no cabin standing out over it. (La
    /// Scheggia's cabin, 3 cm narrower a side, once stood out by 22 cm over a flank that a rail
    /// had pressed in by 26: a wall's end caught it 0.4 m above her centre of gravity.)
    #[test]
    fn a_cabin_goes_in_with_the_side_below_it() {
        let mut pressed = 0;
        for kind in crate::cars::CarKind::ALL {
            let shape = kind.shape();
            let Some(cut) = shape.cut else { continue };
            pressed += 1;
            let line = |a: [f64; 2], b: [f64; 2], top: f64| Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a,
                        b,
                        r: 0.05,
                        y: [-0.5, top],
                    },
                    kind: ObstacleKind::Wall,
                }],
                ..Default::default()
            };
            let low = line([-9.0, 0.0], [9.0, 0.0], cut.y - 0.05);
            let (mut st, mut changes) = (ContactState::default(), Changes::default());
            let mut kin = standing(shape, 0.0, 0.0, 0.0);
            let mut out = Vec::new();
            for k in 0..300 {
                kin.pose.translation.z = -0.05 - cut.low.3 + 0.001 * f64::from(k);
                kin.v = Vector3::new(0.0, 0.0, 1.0);
                resolve(&kin, &low, &mut changes, &mut st, &mut out);
            }
            let (body, cabin) = (st.crush[0][2], st.crush[UPPER][2]);
            assert!(body > 0.2, "{kind:?}: {body:.3}");
            let back = cut.low.3 - cut.high.3;
            assert!(cabin >= body - back, "{kind:?}: {cabin:.3} of {body:.3}");
            // Along a tall wall at the crushed side, nothing pushes.
            kin.pose.translation.z = -0.05 - cut.low.3 + body - 0.005;
            kin.v = Vector3::zeros();
            st.sticks.clear();
            resolve(
                &kin,
                &line([-9.0, 0.0], [9.0, 0.0], 3.0),
                &mut changes,
                &mut st,
                &mut out,
            );
            let push = (out.iter())
                .filter(|c| structure(c.piece as usize) == 0)
                .map(|c| c.force.norm())
                .sum::<f64>();
            assert!(push < 1.0, "{kind:?}: {push:.0} N, {out:?}");
        }
        assert!(pressed > 0);
    }

    /// A wheel corner is crushed as far as it is long and no farther (la Scheggia's was once
    /// 1.94 m of its 0.60, and pushed all the way with 150 kN). Every car, pushed 1 mm a tick:
    /// a wall's end into a front corner outside the body, a wall along the whole car from the
    /// side, and back out. The corner's push goes without a step, none comes after it and none
    /// on the way back, and from the side the body bears before the corner is gone.
    #[test]
    fn a_corner_that_is_used_up_lets_go_and_the_body_bears() {
        let resolve_at = |kin: &CarKin, layout: &Layout, st: &mut ContactState| {
            let mut out = Vec::new();
            resolve(kin, layout, &mut Changes::default(), st, &mut out);
            out
        };
        let (mut ends, mut sides) = (0, 0);
        for (kind, s) in (crate::cars::CarKind::ALL.into_iter()).flat_map(|k| [(k, 1.0), (k, -1.0)])
        {
            // (`s`: the right front corner, the left one.)
            let shape = kind.shape();
            let car = crate::sim_car::built(kind.params());
            let one = if s > 0.0 { 2 } else { 1 };
            let line = |a: [f64; 2], b: [f64; 2]| Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a,
                        b,
                        r: 0.05,
                        y: [-0.5, 3.0],
                    },
                    kind: ObstacleKind::Wall,
                }],
                ..Default::default()
            };
            let mut kin = standing(shape, 0.0, 0.0, 0.0);
            kin.soft = car.params().rim.bottoming;
            assert!(kin.soft >= LEAST_SOFT, "{kind:?}: {:.3} m", kin.soft);
            let fall = WHEEL.cap / kin.soft;
            assert!(
                fall < 1.0 / (1.0 / K_CAR + 1.0 / K_RAIL),
                "{kind:?}: {fall:.0} N/m"
            );
            let corner = shape.pieces[one];
            let (flank, outer) = match s > 0.0 {
                true => (shape.pieces[0].3, corner.3),
                false => (-shape.pieces[0].2, -corner.2),
            };
            let sideways = [true, false].map(|side| {
                let wall = match side {
                    true => line([-9.0, 0.0], [9.0, 0.0]),
                    // (Its end 1 mm clear of the body's side.)
                    false => {
                        let z = s * (flank + 0.051);
                        line([0.0, z], [9.0, z])
                    }
                };
                let (mut st, mut before, mut step) = (ContactState::default(), 0.0, 0.0f64);
                let (mut gone, mut most) = (None, 0.0f64);
                let far = 0.8;
                for k in 0..1600 {
                    // (In as far as 0.8 m, and out again.)
                    let (d, way) = match k < 800 {
                        true => (0.001 * f64::from(k + 1), 1.0),
                        false => (far - 0.001 * f64::from(k - 799), -1.0),
                    };
                    if side {
                        kin.pose.translation.z = s * (-0.05 - flank.max(outer) + d);
                        kin.v = Vector3::new(0.0, 0.0, s * way);
                    } else {
                        kin.pose.translation.z = 0.0;
                        kin.pose.translation.x = -0.05 - corner.1 + d;
                        kin.v = Vector3::new(way, 0.0, 0.0);
                    }
                    let out = resolve_at(&kin, &wall, &mut st);
                    let of = |p: usize| -> f64 {
                        (out.iter().filter(|c| structure(c.piece as usize) == p))
                            .map(|c| c.force.norm())
                            .sum()
                    };
                    let now = of(one);
                    if way > 0.0 {
                        step = step.max(before - now);
                        most = most.max(now);
                        let left = left_of_corner(&kin, &st.crush, one).unwrap();
                        if left.contains(&0.0) && gone.is_none() {
                            gone = Some((d, now, of(0)));
                        }
                    }
                    if gone.is_some_and(|g| g.0 < d || way < 0.0) {
                        assert_eq!(now, 0.0, "{kind:?} {side} at {d:.3}: {out:?}");
                    }
                    if side && k < 800 && d > 0.002 {
                        assert!(of(0) + now > 20e3, "{kind:?} at {d:.3}: {out:?}");
                    }
                    before = now;
                }
                let crush = st.crush[one];
                (gone, most, step, crush)
            });
            eprintln!("{}: from the side, its end: {sideways:.3?}", kind.key());
            let [side, end] = sideways;
            // (Only where the wheels stand out from the body does a wall's end meet one alone.)
            if end.1 > 0.0 {
                ends += 1;
                let long = corner.1 - corner.0;
                let (at, last, _) = end.0.expect("used up");
                assert!((at - long).abs() < 0.03, "{kind:?}: {at:.3} of {long:.3} m");
                assert!(last < 5e3 && end.2 < 5e3, "{kind:?}: {end:?}");
                assert!(end.3[0] < long + 0.03, "{kind:?}: {end:?}");
            }
            if let Some((_, _, body)) = side.0 {
                sides += 1;
                assert!(body > 30e3, "{kind:?}: {side:?}");
                assert!(side.2 < 5e3, "{kind:?}: {side:?}");
            }
        }
        // (Of the game's cars la Scheggia's wheels alone stand outside the body.)
        assert!(ends > 0, "no car's wheel meets a wall's end alone");
        eprintln!("used up from the side: {sides}; by a wall's end alone: {ends}");
        assert!(sides > 0, "no corner is used up from the side");
    }

    /// A player's car on low tyres: a corner's strength still falls slower than any contact pushes back.
    #[test]
    fn a_low_tyre_fades_no_faster_than_the_solver_takes() {
        let mut p = crate::cars::CarKind::ALL[0].params();
        p.rim.bottoming = 0.01;
        let kin = CarKin::of(&crate::sim_car::built(p));
        assert!(WHEEL.cap / kin.soft < 1.0 / (1.0 / K_CAR + 1.0 / K_RAIL), "{:.3} m", kin.soft);
    }

    /// La Scheggia on her roof, nose first towards a low wall that passes under her bonnet: it
    /// pushes her windscreen back, from nothing on. And her bonnet let down on a rail, just
    /// behind her nose: it bears her up. (The first was taken for a wall that bore her roof, and
    /// let her through; the second pushed her nose 0.3 m deep.)
    #[test]
    fn a_car_on_her_roof_meets_a_wall_with_windscreen_and_bonnet() {
        let shape = crate::cars::CarKind::Scheggia.shape();
        let cut = shape.cut.as_ref().expect("a hoop above her body");
        let (nose, roof) = (shape.pieces[0].1, shape.piece_y[0].1);
        let across = |x: f64, y: f64, kind| Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [x, -5.0],
                    b: [x, 5.0],
                    r: 0.12,
                    y: [0.0, y],
                },
                kind,
            }],
            ..Default::default()
        };
        let mut kin = standing(shape, 0.0, 0.0, std::f64::consts::PI);
        let (mut st, mut out) = (ContactState::default(), Vec::new());
        // (0.02 m over the ground with her roof, the wall's top 0.06 m under her bonnet.)
        let gap = roof - cut.y;
        let wall = across(3.0, gap - 0.04, ObstacleKind::Wall);
        kin.pose.translation.y = roof + 0.02;
        kin.v = Vector3::new(4.0, 0.0, 0.0);
        let mut pushed = 0;
        for k in 0..200 {
            kin.pose.translation.x = 3.0 - 0.12 - nose - 0.1 + 0.004 * f64::from(k);
            resolve(&kin, &wall, &mut Changes::default(), &mut st, &mut out);
            assert!(out.is_empty(), "under the bonnet, {k}: {out:?}");
        }
        for k in 0..60 {
            kin.pose.translation.x = 3.0 - 0.12 - cut.high.1 + 0.004 * f64::from(k + 1);
            resolve(&kin, &wall, &mut Changes::default(), &mut st, &mut out);
            pushed += usize::from(body_force(&out).0.x < -10e3);
            for c in &out {
                assert_eq!((c.piece as usize, c.face), (UPPER, 0), "{k}: {out:?}");
                assert!(c.crush <= 0.004 * f64::from(k + 1) + 1e-9, "{k}: {out:?}");
            }
        }
        assert!(pushed > 50, "{pushed}");
        let rail = across(0.0, 2.0, ObstacleKind::Rail);
        let mut st = ContactState::default();
        kin.pose.translation.x = 0.15 - nose;
        kin.v = Vector3::new(0.0, -1.0, 0.0);
        for k in 0..40 {
            kin.pose.translation.y = 2.0 + cut.y - 0.001 * f64::from(k + 1);
            resolve(&kin, &rail, &mut Changes::default(), &mut st, &mut out);
            let f = body_force(&out).0;
            assert!(f.y > 0.0 && f.x.abs() < 1e-6 * f.y, "{k}: {out:?}");
            assert!(
                out.iter().all(|c| (c.piece, c.face) == (0, 4)),
                "{k}: {out:?}"
            );
        }
    }

    /// Way `n` of `nothing_begins_deep_in_a_body`: the most that a face of the body is crushed in
    /// one tick, 4 mm on, in the 0.4 m from the first touch on [m].
    fn begins_deep(shape: &'static CarShape, n: u32) -> f64 {
        // (Spread evenly over the ways: Weyl's sequence, one root for each figure.)
        let u = |root: f64| (f64::from(n) * root.sqrt()).fract();
        let tall = 0.2 + 0.9 * u(2.0);
        let beam = n % 2 == 0;
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [if n % 3 == 0 { -0.5 } else { -9.0 }, 0.0],
                    b: [if n % 3 == 1 { 0.5 } else { 9.0 }, 0.0],
                    r: 0.12,
                    y: [if beam { tall - 0.2 } else { 0.0 }, tall],
                },
                kind: if beam {
                    ObstacleKind::Rail
                } else {
                    ObstacleKind::Wall
                },
            }],
            ..Default::default()
        };
        // (Upright, on her roof, on a side or anyhow, and a little more.)
        let quarter = std::f64::consts::FRAC_PI_2;
        let lie = [0.0, 2.0, 1.0, -1.0, 4.0 * u(3.0), 2.0][n as usize % 6] * quarter;
        let turned = |axis, by| UnitQuaternion::from_axis_angle(&axis, by);
        let mut kin = standing(shape, 0.0, 0.0, 0.0);
        kin.pose.rotation = turned(Vector3::y_axis(), 4.0 * quarter * u(5.0))
            * turned(Vector3::x_axis(), lie + 0.3 * (u(7.0) - 0.5))
            * turned(Vector3::z_axis(), 0.3 * (u(11.0) - 0.5));
        let low = (0..5)
            .flat_map(|p| piece_box(&kin, p))
            .map(|c| c.y - kin.pose.translation.y)
            .fold(f64::MAX, f64::min);
        let slant = 2.0 * (u(13.0) - 0.5);
        let (step, from, steps) = if n % 4 == 3 {
            let from = Vector3::new(0.0, tall + 0.05 - low, 3.0 * slant);
            (Vector3::new(0.0, -0.004, 0.004 * slant), from, 150)
        } else {
            let step = Vector3::new(0.004 * slant, -0.0005 * u(17.0), 0.004);
            let from = Vector3::new(-1000.0 * step.x, 0.02 - low + 0.6 * u(17.0), -4.0);
            (step, from, 1200)
        };
        kin.v = step / TICK;
        let (mut st, mut out) = (ContactState::default(), Vec::new());
        let (mut since, mut most) = (0, 0.0f64);
        for k in 0..steps {
            kin.pose.translation.vector = from + step * f64::from(k);
            let was = st.crush;
            resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
            out.retain(|c| structure(c.piece as usize) == 0);
            since += usize::from(!out.is_empty());
            if since > 100 {
                break;
            }
            for c in &out {
                most = most.max(c.crush - was[c.piece as usize][c.face as usize]);
            }
        }
        most
    }

    /// Every car let down with only her nose over the round end of a wall or a rail: it bears her floor
    /// from the first touch on.
    #[test]
    fn a_round_end_bears_a_nose() {
        for kind in crate::cars::CarKind::ALL {
            let shape = kind.shape();
            let (front, under) = (shape.pieces[0].1, shape.piece_y[0].0);
            for what in [ObstacleKind::Wall, ObstacleKind::Rail] {
                let r = 0.2;
                let layout = Layout {
                    obstacles: vec![Obstacle {
                        shape: Shape::Segment {
                            a: [front - 0.15 + r, 0.0],
                            b: [front + 9.0, 0.0],
                            r,
                            y: [0.4, 0.8],
                        },
                        kind: what,
                    }],
                    ..Default::default()
                };
                let mut kin = standing(shape, 0.0, 0.0, 0.0);
                kin.v = Vector3::new(0.0, -0.001, 0.0) / TICK;
                let (mut st, mut out) = (ContactState::default(), Vec::new());
                let mut touched = None;
                for k in 0..60 {
                    // (2 cm above it, 1 mm down a tick.)
                    let deep = 0.001 * f64::from(k) - 0.02;
                    kin.pose.translation.y = 0.8 - under - deep;
                    resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
                    if let (None, Some(c)) = (touched, out.iter().find(|c| c.piece == 0)) {
                        touched = Some((deep, c.face));
                    }
                }
                let first = touched.map(|(deep, face)| (deep < 0.003, face));
                assert_eq!(first, Some((true, 5)), "{kind:?} {what:?}: {touched:?}");
            }
        }
    }

    /// Every car lies on a wall and slides along it, slowly and faster, on to the next one, over a gap or
    /// round a bend: she lies on that too, and it does not meet her front. A next one 5 cm higher
    /// does, but for the bend under 30 degrees, where the two are one wall (`continues_straight`).
    #[test]
    fn a_car_on_a_wall_slides_on_to_the_next() {
        let nexts = [
            ([0.5, 0.0], [9.0, 0.0]),
            ([0.0, 0.0], [6.9, 5.8]),
            ([0.0, 0.0], [8.5, 3.1]),
        ];
        for kind in crate::cars::CarKind::ALL {
            let shape = kind.shape();
            let (front, under) = (shape.pieces[0].1, shape.piece_y[0].0);
            for next in nexts {
                let wall = |a, b, top| Obstacle {
                    shape: Shape::Segment {
                        a,
                        b,
                        r: 0.2,
                        y: [0.4, top],
                    },
                    kind: ObstacleKind::Wall,
                };
                for (step, sunk, up) in [
                    (0.001, 0.002, 0.0),
                    (0.001, 0.02, 0.0),
                    (0.01, 0.005, 0.0),
                    (0.001, 0.005, 0.05),
                ] {
                    let layout = Layout {
                        obstacles: vec![
                            wall([-9.0, 0.0], [0.0, 0.0], 0.8),
                            wall(next.0, next.1, 0.8 + up),
                        ],
                        ..Default::default()
                    };
                    let mut met = false;
                    let mut kin = standing(shape, 0.0, 0.0, 0.0);
                    kin.pose.translation.y = 0.8 - under - sunk;
                    kin.v = Vector3::new(step, 0.0, 0.0) / TICK;
                    let (mut st, mut out) = (ContactState::default(), Vec::new());
                    for k in 0..(1.5 / step) as u32 {
                        kin.pose.translation.x = -front - 0.3 + step * f64::from(k);
                        resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
                        let body = out.iter().filter(|c| structure(c.piece as usize) == 0);
                        let faces: Vec<_> = body.map(|c| c.face).collect();
                        met |= faces.iter().any(|f| *f != 5);
                        assert!(
                            !faces.is_empty() && (up > 0.0 || !met),
                            "{kind:?} on to {next:?}, {step} m a tick, {sunk} m deep: {faces:?}"
                        );
                    }
                    let end = next != nexts[2];
                    assert_eq!(
                        met,
                        up > 0.0 && end,
                        "{kind:?} on to {next:?}, {up} m higher"
                    );
                }
            }
        }
    }

    /// On her side on the top of a barrier along her, slid over it from her roof's side to her
    /// floor's and back: it bears her up all the way, and the cut between her two boxes, which is
    /// no surface of hers, catches on nothing.
    #[test]
    fn a_car_on_its_side_slides_over_the_cut() {
        let p = crate::cars::CarKind::Scheggia.shape().pieces[0];
        let plan = (p.0, p.1, p.2, p.3);
        let [_, cut] = cut_at_07(plan, plan);
        for kind in [ObstacleKind::Barrier, ObstacleKind::Rail] {
            let layout = Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a: [-5.0, 0.0],
                        b: [5.0, 0.0],
                        r: 0.1,
                        y: [0.0, 0.8],
                    },
                    kind,
                }],
                ..Default::default()
            };
            for roll in [-1.0, 1.0] {
                let roll = roll * std::f64::consts::FRAC_PI_2;
                for down in [true, false] {
                    let mut st = ContactState::default();
                    let mut seen = [0; 2];
                    for k in 0..=400 {
                        // (Which height of hers is over the barrier's middle line.)
                        let part = f64::from(k) / 400.0;
                        let y = 0.5 + 0.4 * if down { 1.0 - part } else { part };
                        let mut kin = standing(cut, 0.0, 0.0, roll);
                        kin.pose.translation.z = -(kin.pose.rotation * Vector3::new(0.0, y, 0.0)).z;
                        kin.pose.translation.y = 0.8 + p.3 - 0.005;
                        let mut out = Vec::new();
                        resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
                        out.retain(|c| structure(c.piece as usize) == 0);
                        let f = body_force(&out).0;
                        let what = format!("{kind:?} {roll:.1} {down} {k}: {out:?}");
                        assert!(f.y > 1e3 && f.xz().norm() < 1e-6, "{what}");
                        for c in &out {
                            seen[usize::from(c.piece as usize == UPPER)] += 1;
                        }
                    }
                    assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
                }
            }
        }
    }

    /// Pressed on through her roof and further, the edge of a wall is not lost at the cut: the
    /// force goes on rising.
    #[test]
    fn a_roof_pressed_in_past_the_cut_goes_on_bearing() {
        let b = crate::cars::CarKind::Scheggia.shape();
        let (p, y) = (b.pieces[0], b.piece_y[0]);
        let [_, cut] = cut_at_07((p.0, p.1, p.2, p.3), (-1.0, 0.3, p.2, p.3));
        let layout = Layout {
            obstacles: vec![Obstacle {
                shape: Shape::Segment {
                    a: [-0.3, -5.0],
                    b: [-0.3, 5.0],
                    r: 0.1,
                    y: [0.0, 0.8],
                },
                kind: ObstacleKind::Wall,
            }],
            ..Default::default()
        };
        let mut st = ContactState::default();
        let mut last = 0.0;
        for k in 1..500 {
            let mut kin = standing(cut, 0.0, 0.0, std::f64::consts::PI);
            kin.pose.translation.y = 0.8 + y.1 - 1e-3 * f64::from(k);
            let mut out = Vec::new();
            resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
            let f = body_force(&out).0.y;
            assert!(f > last - 1.0, "{k} mm: {last} {f} N");
            last = f;
        }
        assert!(last > 90e3, "{last}");
    }

    /// On her roof on a guard rail and on a wall's top, she lies on the upper box; and upright on
    /// it, on the lower: the upper one's underside, inside the car, carries nothing.
    #[test]
    fn a_cut_body_rests_on_its_outer_faces() {
        let b = crate::cars::CarKind::Scheggia.shape();
        let (p, y) = (b.pieces[0], b.piece_y[0]);
        let [_, cut] = cut_at_07((p.0, p.1, p.2, p.3), (-1.0, 0.3, p.2, p.3));
        for (over, up) in [(true, 0.8 + y.1 - 0.01), (false, 0.8 - y.0 - 0.01)] {
            let mut kin = standing(cut, 0.0, 0.0, if over { std::f64::consts::PI } else { 0.0 });
            kin.pose.translation.y = up;
            let layout = Layout {
                obstacles: vec![Obstacle {
                    shape: Shape::Segment {
                        a: [-0.3, -5.0],
                        b: [-0.3, 5.0],
                        r: 0.1,
                        y: [0.0, 0.8],
                    },
                    kind: ObstacleKind::Wall,
                }],
                ..Default::default()
            };
            let mut out = Vec::new();
            static_contacts(&kin, &layout, &mut out);
            let on: Vec<_> = out.iter().map(|c| (c.piece as usize, c.face)).collect();
            assert_eq!(on, [if over { (UPPER, 4) } else { (0, 5) }], "over {over}");
            assert!(out[0].force.y > 0.0 && out[0].force.xz().norm() < 1e-6);
        }
    }

    fn scene_with_walls(walls: Vec<m7_scene::format::Wall>) -> m7_scene::Scene {
        use m7_scene::format::*;
        Scene {
            name: "t".into(),
            title: "t".into(),
            attribution: vec![],
            notes: vec![],
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [0.0, 0.0],
            start: [0.0, 0.0, 0.0],
            sea_level: 0.0,
            waters: Vec::new(),
            water: Default::default(),
            grid: Grid::dense(-10.0, -10.0, 2.0, 11, 11, vec![0.0; 121]),
            cover: CoverGrid::dense(-10.0, -10.0, 4.0, 5, 5, vec![3; 25]),
            roads: vec![],
            rails: vec![],
            barriers: vec![],
            railway: vec![],
            minor: vec![],
            trees: vec![],
            structures: vec![],
            patches: vec![],
            islands: vec![],
            paint: vec![],
            buildings: vec![],
            walls,
            props: vec![],
            scenery: vec![],
            places: vec![],
            panorama: Default::default(),
            rough: RoughSpec::default(),
            world: Default::default(),
        }
    }

    #[test]
    fn retaining_wall_top_is_not_hit_from_above_but_its_face_is_from_below() {
        use m7_scene::format::{wall, Wall};
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        let pts = vec![[1.65, -3.0], [1.65, -1.0], [1.65, 1.0], [1.65, 3.0]];
        // The car is on the ground the wall holds up (its top level with the road, y = 0).
        let above = Layout::road(&scene_with_walls(vec![Wall {
            pts: pts.clone(),
            foot: vec![-3.0; 4],
            top: vec![0.0; 4],
            thick: 0.4,
            kind: wall::RETAINING,
            behind: None,
        }]));
        assert!(above.grid.is_some());
        static_contacts(&kin, &above, &mut out);
        assert!(out.is_empty(), "retaining wall touched from above: {out:?}");
        // The car is at the foot of a retaining wall holding up ground 3 m higher.
        let below = Layout::road(&scene_with_walls(vec![Wall {
            pts: pts.clone(),
            foot: vec![0.0; 4],
            top: vec![3.0; 4],
            thick: 0.4,
            kind: wall::RETAINING,
            behind: None,
        }]));
        static_contacts(&kin, &below, &mut out);
        assert!(
            !out.is_empty(),
            "retaining wall face not touched from below"
        );
        let f: Vector3<f64> = out.iter().map(|c| c.force).sum();
        assert!(f.x < 0.0, "pushes the car back: {f:?}");
        // A free wall standing on the car's ground is touched; one on the ground 3 m
        // below (seen over the edge) is not.
        let free = Layout::road(&scene_with_walls(vec![Wall {
            pts: pts.clone(),
            foot: vec![0.0; 4],
            top: vec![1.8; 4],
            thick: 0.35,
            kind: wall::FREE,
            behind: None,
        }]));
        static_contacts(&kin, &free, &mut out);
        assert!(!out.is_empty());
        let low = Layout::road(&scene_with_walls(vec![Wall {
            pts,
            foot: vec![-3.0; 4],
            top: vec![-1.2; 4],
            thick: 0.35,
            kind: wall::FREE,
            behind: None,
        }]));
        static_contacts(&kin, &low, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn grid_broad_phase_finds_the_same_contacts_as_a_linear_scan() {
        let mut seed: u64 = 0x0B57_AC1E;
        let mut rnd = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut car = car_at_origin();
        let mut touched = 0;
        for _case in 0..20 {
            let mut obstacles = Vec::new();
            for _ in 0..400 {
                let c = [-60.0 + 120.0 * rnd(), -60.0 + 120.0 * rnd()];
                let shape = match (rnd() * 3.0) as u32 {
                    0 => {
                        let (len, a) = (0.1 + 25.0 * rnd(), rnd() * 6.3);
                        let y = if rnd() < 0.3 {
                            UNBOUNDED
                        } else {
                            [-1.0 + 2.0 * rnd() - 1.0, 0.2 + 2.0 * rnd()]
                        };
                        Shape::Segment {
                            a: c,
                            b: [c[0] + len * a.cos(), c[1] + len * a.sin()],
                            r: 0.05 + 0.4 * rnd(),
                            y,
                        }
                    }
                    1 => Shape::Circle {
                        c,
                        r: 0.1 + 1.0 * rnd(),
                    },
                    _ => Shape::Aabb {
                        c,
                        half: [0.2 + 3.0 * rnd(), 0.2 + 3.0 * rnd()],
                    },
                };
                obstacles.push(Obstacle {
                    shape,
                    kind: ObstacleKind::Wall,
                });
            }
            let linear = Layout {
                obstacles: obstacles.clone(),
                ..Default::default()
            };
            let gridded = Layout {
                grid: Some(ObstacleGrid::build(&obstacles)),
                obstacles,
                ..Default::default()
            };
            for _ in 0..200 {
                let (x, z, yaw) = (-70.0 + 140.0 * rnd(), -70.0 + 140.0 * rnd(), rnd() * 6.3);
                car.reset(Vector3::new(x, 0.0, z), yaw);
                let kin = CarKin::of(&car);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                static_contacts(&kin, &linear, &mut a);
                static_contacts(&kin, &gridded, &mut b);
                assert_eq!(a.len(), b.len(), "at ({x:.2}, {z:.2})");
                for (p, q) in a.iter().zip(&b) {
                    assert_eq!((p.point, p.force, p.depth), (q.point, q.force, q.depth));
                }
                touched += usize::from(!a.is_empty());
            }
        }
        assert!(
            touched > 100,
            "too few configurations with contacts: {touched}"
        );
    }

    /// Every car lying on either side touches a wall and a post where its outline is, all the way
    /// round: with 1 cm of its farthest corner in that way in them, and not 1 cm short of them.
    #[test]
    fn a_car_on_its_side_touches_where_its_outline_is() {
        let quarter = std::f64::consts::FRAC_PI_2;
        for kind in crate::cars::CarKind::ALL {
            let shape = kind.shape();
            let mut farthest = 0.0f64;
            for turn in [-quarter, quarter] {
                let pose = Isometry3::from_parts(
                    Vector3::new(0.0, 1.0, 0.0).into(),
                    UnitQuaternion::from_axis_angle(&Vector3::x_axis(), turn),
                );
                let kin = CarKin {
                    pose,
                    cg: pose * Point3::origin(),
                    v: Vector3::zeros(),
                    w: Vector3::zeros(),
                    shape,
                    soft: kind.params().rim.bottoming.max(LEAST_SOFT),
                };
                let geo = CarGeom::of(&kin);
                let corners: Vec<[f64; 2]> = (geo.boxes[..geo.count].iter().flatten())
                    .map(|p| [p.x, p.z])
                    .collect();
                for deg in (0..360).step_by(5) {
                    let (s, c) = f64::from(deg).to_radians().sin_cos();
                    let out = |p: &[f64; 2]| p[0] * c + p[1] * s;
                    let corner = (corners.iter())
                        .max_by(|a, b| out(a).total_cmp(&out(b)))
                        .unwrap();
                    let far = out(corner);
                    farthest = farthest.max(far);
                    let r = 0.1;
                    for (into, touches) in [(0.01, true), (-0.01, false)] {
                        // (The wall's middle line, across the way; the post before the corner.)
                        let d = far - into + r;
                        let end = |t: f64| [d * c - t * s, d * s + t * c];
                        let by = r - into;
                        let wall = Shape::Segment {
                            a: end(-10.0),
                            b: end(10.0),
                            r,
                            y: UNBOUNDED,
                        };
                        let post = Shape::Circle {
                            c: [corner[0] + by * c, corner[1] + by * s],
                            r,
                        };
                        for shape in [wall, post] {
                            let obstacles = vec![Obstacle {
                                shape,
                                kind: ObstacleKind::Wall,
                            }];
                            let layout = Layout {
                                grid: Some(ObstacleGrid::build(&obstacles)),
                                obstacles,
                                ..Default::default()
                            };
                            let mut hits = Vec::new();
                            static_contacts(&kin, &layout, &mut hits);
                            assert_eq!(
                                !hits.is_empty(),
                                touches,
                                "{kind:?} turned {turn:.2}, {deg} deg, its corner {far:.3} m out, \
                                 {into} m into {shape:?}"
                            );
                        }
                    }
                }
            }
            eprintln!(
                "{}: on its side it reaches {farthest:.3} m from the origin; its outline's reach \
                 is {:.3} m",
                kind.key(),
                shape.reach
            );
            assert!(farthest <= shape.reach + 1e-9 && shape.reach <= MAX_REACH);
        }
    }

    /// A body coming down onto a rail of 1 m pieces rests on its beam even while another
    /// piece is in a side contact with the same rail 2 m along (a car going over a rail
    /// with a wheel still against it): the contact on the top is not overridden by the
    /// side passed along the rail.
    #[test]
    fn body_coming_down_onto_a_rail_rests_on_it_beside_a_side_contact() {
        let obstacles: Vec<Obstacle> = (0..20)
            .map(|k| Obstacle {
                shape: Shape::Segment {
                    a: [-10.0 + k as f64, 0.0],
                    b: [-9.0 + k as f64, 0.0],
                    r: 0.12,
                    y: crate::layout::RAIL_BEAM,
                },
                kind: ObstacleKind::Rail,
            })
            .collect();
        let layout = Layout {
            grid: Some(ObstacleGrid::build(&obstacles)),
            obstacles,
            ..Default::default()
        };
        // Across the rail (its axis along Z), the body's floor 3 cm into the beam's top.
        let mut car = car_at_origin();
        let floor = CarKin::of(&car).shape.piece_y[0].0;
        car.set_pose(
            Vector3::new(0.0, crate::layout::RAIL_BEAM[1] - 0.03 - floor, 0.0),
            m7_physics::nalgebra::UnitQuaternion::from_axis_angle(
                &Vector3::y_axis(),
                std::f64::consts::FRAC_PI_2,
            ),
        );
        let kin = CarKin::of(&car);
        // The segment 2-3 m along (index 12): a front wheel in a side contact on it.
        let side = Stick {
            side: -1,
            face: 2,
            end: 0,
            top: false,
            dir: [0.0; 3],
            low: false,
        };
        for seeded in [false, true] {
            let mut st = ContactState::default();
            if seeded {
                st.sticks.push(((1, 12, 0), side));
            }
            let mut out = Vec::new();
            resolve(&kin, &layout, &mut Changes::default(), &mut st, &mut out);
            let up: f64 = out.iter().filter(|c| c.piece == 0).map(|c| c.force.y).sum();
            let across: f64 = out
                .iter()
                .filter(|c| c.piece == 0)
                .map(|c| c.force.z.abs())
                .sum();
            assert!(
                out.iter().any(|c| c.piece == 0 && c.face == 5) && up > 0.0,
                "seeded {seeded}: the floor does not rest on the beam: {out:?}"
            );
            assert!(
                across < 0.5 * up,
                "seeded {seeded}: pushed across the rail {across:.0} N against {up:.0} N up"
            );
        }
    }
}
