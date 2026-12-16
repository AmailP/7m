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

use crate::layout::{Layout, Obstacle, ObstacleKind, Shape};
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::Car;

/// Simple car footprint: rectangles in the chassis frame, `(x0, x1, z0, z1, height)`.
/// `height` is where a cone touches (chassis frame Y); the vertical extent of each piece
/// for the world contacts is `PIECE_Y`.
pub const CAR_PIECES: [(f64, f64, f64, f64, f64); 5] = [
    // Body: nose cone tip to rear panel, cockpit width.
    (-1.42, 1.72, -0.50, 0.50, 0.32),
    // Front wheels / cycle wings.
    (0.81, 1.41, -0.80, -0.54, 0.27),
    (0.81, 1.41, 0.54, 0.80, 0.27),
    // Rear wheels / rear wings.
    (-1.43, -0.79, -0.80, -0.50, 0.30),
    (-1.43, -0.79, 0.50, 0.80, 0.30),
];

/// Vertical extent of each piece (chassis frame Y, the ground at 0) [m]: the body from
/// its floor to the scuttle and cockpit sides (the frame's nodes span 0.12-1.05 m, the
/// top being the narrow roll hoop), the wheel corners from the ground to the top of the
/// tyre (radius 0.27 m) and its cycle wing.
pub const PIECE_Y: [(f64, f64); 5] = [
    (0.10, 0.85),
    (0.0, 0.58),
    (0.0, 0.58),
    (0.0, 0.58),
    (0.0, 0.58),
];

/// A car's contact outline: five pieces (the body, then the wheel corners FL, FR, RL, RR)
/// as rectangles in the chassis frame (`CAR_PIECES`' layout) with their vertical extents
/// (`PIECE_Y`'s). Every car has the same five pieces, so the crush memory and the plateaus
/// (`car_plateau`) are shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarShape {
    pub pieces: [(f64, f64, f64, f64, f64); 5],
    pub piece_y: [(f64, f64); 5],
}

/// The roadster: `CAR_PIECES` and `PIECE_Y`.
pub const ROADSTER_SHAPE: CarShape = CarShape {
    pieces: CAR_PIECES,
    piece_y: PIECE_Y,
};

/// The hatchback 4x4 (chassis frame: origin mid-wheelbase, the wheelbase 2.17 m, tracks
/// 1.254 / 1.258 m, 145-section tyres): the body is the whole box from bumper to bumper
/// (overhangs 0.585 / 0.635 m), the body's width (1.485 m), from the sills (0.18 m off
/// the ground) to the roof (1.46 m); the wheels sit inside it, so the wheel corners are
/// only the tyres below the sills (where a low kerb or a step meets them first). Cones
/// touch the body at its bumper height and the tyres at mid-height.
pub const HATCH_4X4_SHAPE: CarShape = CarShape {
    pieces: [
        (-1.72, 1.67, -0.74, 0.74, 0.40),
        (0.805, 1.365, -0.70, -0.555, 0.14),
        (0.805, 1.365, 0.555, 0.70, 0.14),
        (-1.365, -0.805, -0.70, -0.555, 0.14),
        (-1.365, -0.805, 0.555, 0.70, 0.14),
    ],
    piece_y: [
        (0.18, 1.40),
        (0.0, 0.18),
        (0.0, 0.18),
        (0.0, 0.18),
        (0.0, 0.18),
    ],
};

/// The city car (chassis frame: origin mid-wheelbase, the wheelbase 1.84 m, tracks 1.121 /
/// 1.135 m, 125-section tyres of 0.255 m radius): the body is the whole box from bumper to
/// bumper (2.97 m, overhangs 0.50 / 0.63 m), the body's width (1.32 m), from the sills
/// (0.19 m off the ground) to the roof (1.32 m); the wheels sit inside it, so the wheel
/// corners are only the tyres below the sills. Cones touch the body at its bumper height
/// and the tyres at mid-height.
pub const CITY_CAR_SHAPE: CarShape = CarShape {
    pieces: [
        (-1.55, 1.42, -0.66, 0.66, 0.35),
        (0.665, 1.175, -0.625, -0.498, 0.13),
        (0.665, 1.175, 0.498, 0.625, 0.13),
        (-1.175, -0.665, -0.63, -0.505, 0.13),
        (-1.175, -0.665, 0.505, 0.63, 0.13),
    ],
    piece_y: [
        (0.19, 1.28),
        (0.0, 0.19),
        (0.0, 0.19),
        (0.0, 0.19),
        (0.0, 0.19),
    ],
};

/// The cup hatchback on tyre set `set` (chassis frame: origin mid-wheelbase), from its
/// physics (`m7_physics::cars::cup_hatchback`: wheelbase, tracks, the fitted tyre's
/// radius and section width, the loaded wheel centres' height) and its drawn body: the
/// body is the whole box from bumper to bumper (3.828 m, overhangs 0.77 / 0.612 m), the
/// body's width (1.634 m), from the sills to the roof as drawn (0.17 and 1.31 m over the
/// prop's ground, moved by how much the physics' wheel centres sit above or below the
/// prop's 0.25 m, as the driven body is); the wheels sit inside it, so the wheel corners
/// are only the tyres below the sills. The frame's ground is the slick's: the bigger road
/// tyre reaches below it by the difference of the radii (the axles do not move in the
/// frame, the tyre lifts the car). Cones touch the body at its bumper height and the
/// tyres at mid-height.
pub fn cup_hatch_shape(set: crate::tuning::CupTyres) -> &'static CarShape {
    use m7_physics::cars::cup_hatchback as ch;
    static SHAPES: [std::sync::OnceLock<CarShape>; 2] = [std::sync::OnceLock::new(), std::sync::OnceLock::new()];
    let (i, r, w) = match set {
        crate::tuning::CupTyres::Slick => (0, ch::SLICK_RADIUS, ch::SLICK_WIDTH),
        crate::tuning::CupTyres::Road => (1, ch::ROAD_RADIUS, ch::ROAD_WIDTH),
    };
    SHAPES[i].get_or_init(|| {
        let hw = 0.5 * w;
        let xa = 0.5 * ch::WHEELBASE;
        let (tf, tr) = (0.5 * ch::TRACK_FRONT, 0.5 * ch::TRACK_REAR);
        // (The prop's axle height, sills and roof [m]: `vehicles`, as drawn.)
        let lift = ch::wheel_centre_y(ch::Trim::Cup) - 0.25;
        let (sill, roof) = (0.17 + lift, 1.31 + lift);
        let ground = ch::SLICK_RADIUS - r;
        let mid = ground + 0.5 * r;
        CarShape {
            pieces: [
                (-1.835, 1.993, -0.817, 0.817, 0.36),
                (xa - r, xa + r, -tf - hw, -tf + hw, mid),
                (xa - r, xa + r, tf - hw, tf + hw, mid),
                (-xa - r, -xa + r, -tr - hw, -tr + hw, mid),
                (-xa - r, -xa + r, tr - hw, tr + hw, mid),
            ],
            piece_y: [(sill, roof), (ground, sill), (ground, sill), (ground, sill), (ground, sill)],
        }
    })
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
    match (piece, face) {
        (0, 0) => &BODY_FRONT,
        (0, 1) => &BODY_REAR,
        (0, 4) => &BODY_TOP,
        (0, 5) => &BODY_BOTTOM,
        (0, _) => &BODY_SIDE,
        _ => &WHEEL,
    }
}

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
}

/// Contact memory: permanent crush of every car piece face (reset with the car), the
/// deflection of every guard rail touched (kept for the drive in this scene), and the
/// sides / faces of the contacts in progress.
#[derive(Clone, Debug, Default)]
pub struct ContactState {
    /// Permanent crush per car piece and face (`N_FACES`) [m].
    pub crush: [[f64; N_FACES]; 5],
    /// Permanent deflection of rail obstacles at `RAIL_NODE` spacing, by obstacle index.
    pub rails: std::collections::BTreeMap<u32, Vec<f64>>,
    sticks: Vec<((u8, u32, u8), Stick)>,
    /// Per piece face in contact: the energy the contact may still give back [J] (see
    /// `resolve`).
    tank: [[f64; N_FACES]; 5],
}

impl ContactState {
    /// A new (or repaired) car: no crush, no contact in progress. The rails stay bent.
    pub fn reset_car(&mut self) {
        self.crush = [[0.0; N_FACES]; 5];
        self.sticks.clear();
        self.tank = [[0.0; N_FACES]; 5];
    }

    /// Largest crush of any car piece face [m].
    pub fn max_crush(&self) -> f64 {
        self.crush.iter().flatten().cloned().fold(0.0, f64::max)
    }

    /// Largest permanent deflection of any guard rail [m].
    pub fn max_rail_deflection(&self) -> f64 {
        self.rails.values().flatten().cloned().fold(0.0, f64::max)
    }
}

/// Rigid-body snapshot of the car used by all contact code during one tick.
#[derive(Clone, Copy)]
pub struct CarKin {
    pub pose: Isometry3<f64>,
    pub cg: Point3<f64>,
    pub v: Vector3<f64>,
    /// Angular velocity, world axes.
    pub w: Vector3<f64>,
    /// The car's outline.
    pub shape: &'static CarShape,
}

impl CarKin {
    /// The roadster's outline (`ROADSTER_SHAPE`).
    pub fn of(car: &Car) -> CarKin {
        Self::with_shape(car, &ROADSTER_SHAPE)
    }

    pub fn with_shape(car: &Car, shape: &'static CarShape) -> CarKin {
        let pose = car.chassis_pose();
        CarKin {
            pose,
            cg: car.cg_position(),
            v: car.velocity(),
            w: pose.rotation * car.angular_velocity(),
            shape,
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

/// Closest point on a rectangle to `p` (chassis frame 2D) and the outward normal from the
/// rectangle toward `p`, with signed distance (negative when inside).
pub fn rect_closest(piece: &(f64, f64, f64, f64, f64), p: [f64; 2]) -> ([f64; 2], [f64; 2], f64) {
    let (x0, x1, z0, z1, _) = *piece;
    let inside = p[0] > x0 && p[0] < x1 && p[1] > z0 && p[1] < z1;
    if !inside {
        let q = [p[0].clamp(x0, x1), p[1].clamp(z0, z1)];
        let d = [p[0] - q[0], p[1] - q[1]];
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
        (q, [d[0] / len, d[1] / len], len)
    } else {
        // Nearest face.
        let faces = [
            (p[0] - x0, [-1.0, 0.0]),
            (x1 - p[0], [1.0, 0.0]),
            (p[1] - z0, [0.0, -1.0]),
            (z1 - p[1], [0.0, 1.0]),
        ];
        let mut best = faces[0];
        for f in faces {
            if f.0 < best.0 {
                best = f;
            }
        }
        let q = [p[0] + best.1[0] * best.0, p[1] + best.1[1] * best.0];
        (q, best.1, -best.0)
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
    /// Guard rail: obstacle index and deflection node.
    rail: Option<(u32, usize)>,
}

/// Face of a car piece loaded by a push in the local direction (dx, dz): front / rear
/// within 50 degrees of the car's axis (an oblique corner hit crushes the front or rear
/// structure behind that corner, not the short side), else a side.
fn face_of(dx: f64, dz: f64) -> usize {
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
    let (y0, y1) = kin.shape.piece_y[pi];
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
/// (`ContactState::crush`, `ContactState::rails`).
type Memory<'a> = (
    &'a [[f64; N_FACES]; 5],
    &'a std::collections::BTreeMap<u32, Vec<f64>>,
);

/// Permanent deflection of rail obstacle `oi` (length `len`) at the parameter `t` [m].
fn rail_deflection(
    rails: &std::collections::BTreeMap<u32, Vec<f64>>,
    oi: u32,
    len: f64,
    t: f64,
) -> f64 {
    rails
        .get(&oi)
        .and_then(|v| v.get((t * len / RAIL_NODE).round() as usize))
        .copied()
        .unwrap_or(0.0)
}

/// Per-tick scratch geometry of the car: piece boxes and the body's ground centre.
struct CarGeom {
    boxes: [[Point3<f64>; 8]; 5],
    centre: [f64; 2],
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
    let mut caps: [([f64; 2], [f64; 2], f64); 4] = [([0.0; 2], [0.0; 2], 0.0); 4];
    let (n, y) = match ob.shape {
        Shape::Circle { c, r } => {
            if (c[0] - car_pos[0]).hypot(c[1] - car_pos[1]) > r + 3.0 {
                return;
            }
            caps[0] = (c, c, r);
            (1, crate::layout::UNBOUNDED)
        }
        Shape::Segment { a, b, r, y } => {
            // Broad phase: the car fits in a 2.2 m sphere around its origin.
            if seg_dist(a, b, car_pos).0 > r + 2.5 {
                return;
            }
            caps[0] = (a, b, r);
            (1, y)
        }
        Shape::Aabb { c, half } => {
            if (car_pos[0] - c[0]).abs() > half[0] + 2.5
                || (car_pos[1] - c[1]).abs() > half[1] + 2.5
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
    for (pi, bx) in geo.boxes.iter().enumerate() {
        // The part of the piece within the obstacle's height range (none: it passes over
        // or under, e.g. a deck above a valley wall, the top of a retaining wall).
        clip_slab(bx, y, &mut pts);
        if pts.is_empty() {
            continue;
        }
        let ymid = pts.iter().map(|p| p.y).sum::<f64>() / pts.len() as f64;
        let ycentre = bx.iter().map(|p| p.y).sum::<f64>() / 8.0;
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
            // A piece whose centre is above the top of a line obstacle (a guard rail, a
            // barrier, a wall or a building side with a top) rests on it if it came down
            // onto it: the top edges are less deep in its lower face than the line is in
            // its side (each beyond the crush of that face and the rail's deflection
            // there; the side that of a contact in progress on the same polyline, if
            // any), and the same piece is not already against the side of the polyline
            // within `HINT_REACH` (a piece cannot be beside a rail and on it a few metres
            // along: it is sliding along it, its box's centre near the top of the beam).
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
            let top = match stick {
                Some(st) => st.top,
                None => {
                    a != b
                        && y[1].is_finite()
                        && ycentre > y[1]
                        && face_line_depth(bx, down(), a, b, r, y[1]).is_none_or(|(v, ..)| {
                            let v = v - memory.0[pi][down()];
                            capsule_hit(kin, &pts, &hull, ymid, a, b, r, None, &hint, geo.centre)
                                .is_none_or(|(h, _, _, t, st)| {
                                    let q = match ob.kind {
                                        ObstacleKind::Rail => {
                                            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                                            rail_deflection(memory.1, oi, len, t)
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
                let face = stick.map_or_else(down, |st| st.face as usize);
                let Some((depth, point, o)) = face_line_depth(bx, face, a, b, r, y[1]) else {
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
                    },
                ));
                out.push(Hit {
                    piece: pi,
                    face,
                    depth,
                    n: -o,
                    point,
                    kind: ob.kind,
                    rail: None,
                });
                continue;
            }
            let Some((depth, nl, point, t, st)) =
                capsule_hit(kin, &pts, &hull, ymid, a, b, r, stick, hint, geo.centre)
            else {
                continue;
            };
            // The end of a segment where the line goes on nearly straight (a rail or wall
            // polyline) is not an end: the next segment's line takes the contact.
            if st.end != 0
                && a != b
                && n == 1
                && continues_straight(layout, oi, if st.end == 1 { (a, b) } else { (b, a) })
            {
                continue;
            }
            sticks.push((key, st));
            let rail = match (ob.kind, ob.shape) {
                (ObstacleKind::Rail, Shape::Segment { a, b, .. }) => {
                    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                    Some((oi, (t * len / RAIL_NODE).round() as usize))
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
                rail,
            });
        }
    }
}

/// Raise the deflection of rail obstacle `o` at node `k` to `top` and spread the dent
/// along the beam (at most `RAIL_SLOPE`), on into the rail segments joined to its ends.
fn spread_dent(
    layout: &Layout,
    rails: &mut std::collections::BTreeMap<u32, Vec<f64>>,
    o: u32,
    k: usize,
    top: f64,
    level: u32,
) {
    let Shape::Segment { a, b, .. } = layout.obstacles[o as usize].shape else {
        return;
    };
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let v = rails
        .entry(o)
        .or_insert_with(|| vec![0.0; (len / RAIL_NODE).round() as usize + 1]);
    if v.len() <= k {
        v.resize(k + 1, 0.0);
    }
    if v[k] >= top {
        return;
    }
    for (j, x) in v.iter_mut().enumerate() {
        *x = x.max(top - RAIL_SLOPE * RAIL_NODE * (j as f64 - k as f64).abs());
    }
    if level > 64 {
        return;
    }
    let kpos = (k as f64 * RAIL_NODE).min(len);
    for (end, dist) in [(a, kpos), (b, len - kpos)] {
        let rest = top - RAIL_SLOPE * dist;
        if rest <= 1e-4 {
            continue;
        }
        let near: Vec<u32> = match &layout.grid {
            Some(g) => g.query(end[0], end[1]).to_vec(),
            None => (0..layout.obstacles.len() as u32).collect(),
        };
        for i in near {
            let ob = &layout.obstacles[i as usize];
            let (ObstacleKind::Rail, Shape::Segment { a: na, b: nb, .. }) = (ob.kind, ob.shape)
            else {
                continue;
            };
            if i == o {
                continue;
            }
            let nlen = (nb[0] - na[0]).hypot(nb[1] - na[1]);
            let close = |p: [f64; 2]| (p[0] - end[0]).hypot(p[1] - end[1]) < 0.05;
            if close(na) {
                spread_dent(layout, rails, i, 0, rest, level + 1);
            } else if close(nb) {
                spread_dent(
                    layout,
                    rails,
                    i,
                    (nlen / RAIL_NODE).round() as usize,
                    rest,
                    level + 1,
                );
            }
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
/// car and the deflection of guard rails.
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
pub fn resolve(kin: &CarKin, layout: &Layout, st: &mut ContactState, out: &mut Vec<ContactForce>) {
    out.clear();
    let car_pos = [kin.pose.translation.x, kin.pose.translation.z];
    let old = std::mem::take(&mut st.sticks);
    if !kin.is_finite() {
        return;
    }
    let boxes: [[Point3<f64>; 8]; 5] = std::array::from_fn(|i| piece_box(kin, i));
    let c = boxes[0].iter().fold(Vector3::zeros(), |s, p| s + p.coords) / 8.0;
    let geo = CarGeom {
        boxes,
        centre: [c.x, c.z],
    };
    let mut hits = Vec::new();
    // Faces out of contact store nothing.
    let tank0 = std::mem::take(&mut st.tank);
    match &layout.grid {
        Some(g) => {
            for &i in g.query(car_pos[0], car_pos[1]) {
                obstacle_hits(
                    kin,
                    &geo,
                    layout,
                    i,
                    &layout.obstacles[i as usize],
                    car_pos,
                    &old,
                    (&st.crush, &st.rails),
                    &mut st.sticks,
                    &mut hits,
                );
            }
        }
        None => {
            for (i, ob) in layout.obstacles.iter().enumerate() {
                obstacle_hits(
                    kin,
                    &geo,
                    layout,
                    i as u32,
                    ob,
                    car_pos,
                    &old,
                    (&st.crush, &st.rails),
                    &mut st.sticks,
                    &mut hits,
                );
            }
        }
    }
    if hits.is_empty() {
        return;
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

    // Unknowns: crush per (piece, face), deflection per rail node.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut nodes: Vec<(u32, usize)> = Vec::new();
    let mut gi = Vec::with_capacity(hits.len());
    let mut bi = Vec::with_capacity(hits.len());
    for h in &hits {
        let g = (h.piece, h.face);
        gi.push(groups.iter().position(|x| *x == g).unwrap_or_else(|| {
            groups.push(g);
            groups.len() - 1
        }));
        bi.push(h.rail.map(|b| {
            nodes.iter().position(|x| *x == b).unwrap_or_else(|| {
                nodes.push(b);
                nodes.len() - 1
            })
        }));
    }
    for &(oi, k) in &nodes {
        let len = match layout.obstacles[oi as usize].shape {
            Shape::Segment { a, b, .. } => (b[0] - a[0]).hypot(b[1] - a[1]),
            _ => 0.0,
        };
        let v = st
            .rails
            .entry(oi)
            .or_insert_with(|| vec![0.0; (len / RAIL_NODE).round() as usize + 1]);
        if v.len() <= k {
            v.resize(k + 1, 0.0);
        }
    }
    let c0: Vec<f64> = groups.iter().map(|&(p, f)| st.crush[p][f]).collect();
    let q0: Vec<f64> = nodes.iter().map(|&(o, k)| st.rails[&o][k]).collect();
    let k_rail = K_CAR * K_RAIL / (K_CAR + K_RAIL);
    let stiff: Vec<f64> = bi
        .iter()
        .map(|b| if b.is_some() { k_rail } else { K_CAR })
        .collect();
    let (mut c, mut q) = (c0.clone(), q0.clone());
    let qof = |q: &[f64], i: usize| bi[i].map_or(0.0, |b| q[b]);
    for _sweep in 0..12 {
        for b in 0..nodes.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| bi[i] == Some(b)).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - c[gi[i]] - q0[b])
                .fold(0.0, f64::max);
            q[b] = solve_down(q0[b], span, |x| {
                mine.iter()
                    .map(|&i| stiff[i] * (hits[i].depth - c[gi[i]] - x).max(0.0))
                    .sum::<f64>()
                    - RAIL.force(x)
            });
        }
        for g in 0..groups.len() {
            let mine: Vec<usize> = (0..hits.len()).filter(|&i| gi[i] == g).collect();
            let span = mine
                .iter()
                .map(|&i| hits[i].depth - qof(&q, i) - c0[g])
                .fold(0.0, f64::max);
            let plateau = car_plateau(groups[g].0, groups[g].1);
            c[g] = solve_down(c0[g], span, |x| {
                mine.iter()
                    .map(|&i| stiff[i] * (hits[i].depth - qof(&q, i) - x).max(0.0))
                    .sum::<f64>()
                    - plateau.force(x)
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
    for (b, &(o, k)) in nodes.iter().enumerate() {
        spread_dent(layout, &mut st.rails, o, k, q[b], 0);
    }
    let first = out.len();
    let mut group_of = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let e = h.depth - c[gi[i]] - qof(&q, i);
        if e <= 0.0 {
            continue;
        }
        let f_el = stiff[i] * e;
        let v = kin.point_velocity(&h.point);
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
            deflection: qof(&q, i),
            piece: h.piece as u8,
            face: h.face as u8,
        });
        group_of.push((gi[i], 0.5 * stiff[i] * e * e, h.n * fn_, ft, v));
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

/// Simulation tick the contact forces are held over [s] (`sim::DT`).
const TICK: f64 = crate::sim::DT;

/// `resolve` for a new car against new rails (no memory): tests and one-off queries.
#[cfg(test)]
pub fn static_contacts(kin: &CarKin, layout: &Layout, out: &mut Vec<ContactForce>) {
    resolve(kin, layout, &mut ContactState::default(), out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ObstacleGrid;
    use crate::layout::UNBOUNDED;
    use m7_physics::CarParams;

    fn car_at_origin() -> Car {
        let mut car = Car::new(CarParams::roadster());
        car.reset(Vector3::new(0.0, 0.0, 0.0), 0.0);
        car
    }

    #[test]
    fn guard_rail_segment_pushes_the_car_away() {
        let car = car_at_origin();
        let kin = CarKin::of(&car);
        let mut out = Vec::new();
        // A rail across the nose (x = 1.65, nose tip at 1.72), and one along the right side.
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
        assert!(
            PIECE_Y
                .iter()
                .all(|&(lo, hi)| lo >= 0.0 && hi < 0.9 && hi > lo),
            "piece heights {PIECE_Y:?}"
        );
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
            bridge_groups: vec![],
            places: vec![],
            panorama: Default::default(),
            rough: RoughSpec::default(),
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
        }]));
        static_contacts(&kin, &free, &mut out);
        assert!(!out.is_empty());
        let low = Layout::road(&scene_with_walls(vec![Wall {
            pts,
            foot: vec![-3.0; 4],
            top: vec![-1.2; 4],
            thick: 0.35,
            kind: wall::FREE,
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
        let floor = PIECE_Y[0].0;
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
        };
        for seeded in [false, true] {
            let mut st = ContactState::default();
            if seeded {
                st.sticks.push(((1, 12, 0), side));
            }
            let mut out = Vec::new();
            resolve(&kin, &layout, &mut st, &mut out);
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
