//! Penalty contact between the car and the static world (walls, islands, poles, parked
//! cars). Forces go into the physics through `Car::add_external_force`, recomputed before
//! every 1 ms physics call. Contact is horizontal only (the physics owns the ground).

use crate::layout::{Layout, Shape};
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::Car;

/// Simple car footprint: rectangles in the chassis frame, `(x0, x1, z0, z1, height)`.
/// Height is where the contact force acts (chassis frame Y).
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

/// Contact parameters (per contact point).
pub const K_CONTACT: f64 = 6.0e5; // N/m
/// Hunt–Crossley damping [s/m]: force = k d (1 + beta * approach speed). The damping
/// grows with depth (no force jump at first touch) and the force vanishes once the car
/// separates faster than 1/beta, so a crash cannot bounce the car back hard.
pub const BETA_CONTACT: f64 = 0.5;
/// Small linear damping for resting contact [N s/m].
pub const C_CONTACT: f64 = 3.0e3;
/// Tangential friction coefficient and its low-speed regularisation [N s/m].
pub const MU_CONTACT: f64 = 0.35;
pub const CT_CONTACT: f64 = 1.5e4;
/// Force cap per point at first touch [N]; it rises with depth (see `D_PROG`) so a fast
/// impact on a single point (a pole) is stopped within a short distance, and stops rising
/// at `D_CAP` so a deep reset overlap cannot explode.
pub const F_MAX: f64 = 2.5e5;
/// Depth over which stiffness and force cap double [m] (progressive crush).
pub const D_PROG: f64 = 0.10;
/// Depth beyond which the force cap no longer grows [m].
pub const D_CAP: f64 = 0.30;

/// Rigid-body snapshot of the car used by all contact code during one tick.
#[derive(Clone, Copy)]
pub struct CarKin {
    pub pose: Isometry3<f64>,
    pub cg: Point3<f64>,
    pub v: Vector3<f64>,
    /// Angular velocity, world axes.
    pub w: Vector3<f64>,
}

impl CarKin {
    pub fn of(car: &Car) -> CarKin {
        let pose = car.chassis_pose();
        CarKin { pose, cg: car.cg_position(), v: car.velocity(), w: pose.rotation * car.angular_velocity() }
    }

    /// World velocity of a world point attached to the chassis.
    pub fn point_velocity(&self, p: &Point3<f64>) -> Vector3<f64> {
        self.v + self.w.cross(&(p - self.cg))
    }

    /// Chassis-frame (x, z) of a world point.
    pub fn to_local2(&self, p: [f64; 2], y: f64) -> [f64; 2] {
        let l = self.pose.inverse_transform_point(&Point3::new(p[0], y, p[1]));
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
        let faces = [(p[0] - x0, [-1.0, 0.0]), (x1 - p[0], [1.0, 0.0]), (p[1] - z0, [0.0, -1.0]), (z1 - p[1], [0.0, 1.0])];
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
    pub depth: f64,
}

/// Penalty force along `n` (unit, horizontal, pushing the car) at `point` for penetration
/// `depth`, with damping and Coulomb friction against the static world.
fn penalty(kin: &CarKin, point: Point3<f64>, n: Vector3<f64>, depth: f64) -> ContactForce {
    let v = kin.point_velocity(&point);
    let vn = v.dot(&n);
    let prog = 1.0 + depth / D_PROG;
    let cap = F_MAX * (1.0 + depth.min(D_CAP) / D_PROG);
    let fn_ = (K_CONTACT * depth * prog * (1.0 - BETA_CONTACT * vn) - C_CONTACT * vn).clamp(0.0, cap);
    let vt = Vector3::new(v.x, 0.0, v.z) - n * vn;
    let vt_len = vt.norm();
    let ft = if vt_len > 1e-6 { -vt / vt_len * (MU_CONTACT * fn_).min(CT_CONTACT * vt_len) } else { Vector3::zeros() };
    ContactForce { point, force: n * fn_ + ft, depth }
}

/// All contacts between the car footprint and the static obstacles.
pub fn static_contacts(kin: &CarKin, layout: &Layout, out: &mut Vec<ContactForce>) {
    out.clear();
    let car_pos = [kin.pose.translation.x, kin.pose.translation.z];
    for ob in &layout.obstacles {
        match ob.shape {
            Shape::Circle { c, r } => {
                if (c[0] - car_pos[0]).hypot(c[1] - car_pos[1]) > r + 3.0 {
                    continue;
                }
                for piece in &CAR_PIECES {
                    let lc = kin.to_local2(c, piece.4);
                    let (q, nrm, dist) = rect_closest(piece, lc);
                    let depth = r - dist;
                    if depth > 0.0 {
                        // nrm points from the car toward the pole: push the car the other way.
                        let n = -kin.dir_to_world(nrm[0], nrm[1]);
                        let point = kin.to_world(q[0], piece.4, q[1]);
                        out.push(penalty(kin, point, n, depth));
                    }
                }
            }
            Shape::Aabb { c, half } => {
                // Broad phase.
                if (car_pos[0] - c[0]).abs() > half[0] + 2.5 || (car_pos[1] - c[1]).abs() > half[1] + 2.5 {
                    continue;
                }
                for piece in &CAR_PIECES {
                    let (x0, x1, z0, z1, y) = *piece;
                    let xm = 0.5 * (x0 + x1);
                    let zm = 0.5 * (z0 + z1);
                    // Car sample points inside the box.
                    for (x, z) in [(x0, z0), (x0, z1), (x1, z0), (x1, z1), (xm, z0), (xm, z1), (x0, zm), (x1, zm)] {
                        let p = kin.to_world(x, y, z);
                        let d = [p.x - c[0], p.z - c[1]];
                        let pen_x = half[0] - d[0].abs();
                        let pen_z = half[1] - d[1].abs();
                        if pen_x > 0.0 && pen_z > 0.0 {
                            let (depth, n) = if pen_x < pen_z {
                                (pen_x, Vector3::new(d[0].signum(), 0.0, 0.0))
                            } else {
                                (pen_z, Vector3::new(0.0, 0.0, d[1].signum()))
                            };
                            out.push(penalty(kin, p, n, depth));
                        }
                    }
                    // Box corners inside the car piece.
                    for (sx, sz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                        let corner = [c[0] + sx * half[0], c[1] + sz * half[1]];
                        let lc = kin.to_local2(corner, y);
                        let (q, nrm, dist) = rect_closest(piece, lc);
                        if dist < 0.0 {
                            // Corner is inside; move the car away from it (against the face normal).
                            let n = -kin.dir_to_world(nrm[0], nrm[1]);
                            let point = kin.to_world(q[0], y, q[1]);
                            out.push(penalty(kin, point, n, -dist));
                        }
                    }
                }
            }
        }
    }
}
