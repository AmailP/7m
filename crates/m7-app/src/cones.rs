//! Knockable traffic cones: small app-side rigid bodies (semi-implicit Euler at the physics
//! rate) with penalty contact against the ground and the car's outline. The car gets the
//! equal and opposite force through `add_external_force`.
//!
//! The car contact follows the geometry: each piece of the car's outline (`CarShape`) is a
//! box from its lower edge up, and it meets the cone either with a face (a rim point or the
//! tip inside the box: the face's normal, horizontal in the car's frame) or with its lower
//! edge on the flank (the edge inside the cone: the flank's normal at the deepest point of
//! the edge). The flank leans back from the vertical by the cone's half angle
//! (atan(0.17 / 0.50) = 18.8 deg), so a bumper edge above the base presses the cone away
//! and down (sin 18.8 deg = 0.32 of the normal force), and friction along the flank
//! (0.3 x cos 18.8 deg = 0.28) almost cancels that while the edge slides up it: a hit
//! pushes the cone and tips it over, it does not lift it. The force acts where the two
//! meet, so the tipping torque comes from where the edge meets the flank.

use crate::contact::CarKin;
use m7_physics::nalgebra::{Matrix3, Point3, Quaternion, UnitQuaternion, Vector3};
use m7_physics::Terrain;

pub const CONE_HEIGHT: f64 = 0.50;
pub const CONE_BASE: f64 = 0.17; // base half width / rim radius
const MASS: f64 = 1.2;
const COM_Y: f64 = 0.12; // centre of mass above the base (heavy rubber base)
const G: f64 = 9.81;
const K_GROUND: f64 = 6.0e4; // per sample point
const C_GROUND: f64 = 90.0;
const MU_GROUND: f64 = 0.6;
const CT_GROUND: f64 = 40.0;
/// Normal stiffness of the cone against the car [N/m] (the cone's thin PVC wall giving:
/// an estimate, kept from before) and its damping [N s/m]. On the 1.2 kg cone they make a
/// contact of sqrt(K/m) = 158 rad/s (25 Hz) with a damping ratio C / (2 sqrt(K m)) = 0.40,
/// a restitution exp(-pi z / sqrt(1 - z^2)) = 0.26 and half a period of 22 ms: inside the
/// 0.2-0.5 estimated for a hollow PVC cone against a steel or plastic bumper (a soft,
/// thin-walled body folding at the contact; estimate, no measured figure found), so the
/// damping is kept, not set from a target.
const K_CAR: f64 = 3.0e4;
const C_CAR: f64 = 150.0;
/// PVC on painted steel or plastic (estimate: dry polymer-on-paint friction, 0.3-0.4).
const MU_CAR: f64 = 0.3;
/// Most a contact presses [N]: kept from before, not derived (a deep overlap, the car over
/// a cone, does not throw it out at the full penalty force).
const F_CAR_MAX: f64 = 2000.0;

#[derive(Clone, Debug)]
pub struct Cone {
    /// Centre of mass, world.
    pub x: Vector3<f64>,
    pub q: UnitQuaternion<f64>,
    pub v: Vector3<f64>,
    /// Angular velocity, world.
    pub w: Vector3<f64>,
    pub asleep: bool,
    quiet: f64,
    pub hit: bool,
    /// The walls of its own place (x0, x1, z0, z1): lot, yard or loop.
    bounds: [f64; 4],
}

/// Body-frame inertia about the CoM (Y is the cone axis).
fn inertia() -> Matrix3<f64> {
    Matrix3::from_diagonal(&Vector3::new(0.014, 0.011, 0.014))
}

/// Sample points in the body frame relative to the base centre: base rim and tip.
fn sample_points() -> [Vector3<f64>; 9] {
    let mut p = [Vector3::zeros(); 9];
    for (k, item) in p.iter_mut().enumerate().take(8) {
        let a = k as f64 / 8.0 * std::f64::consts::TAU;
        *item = Vector3::new(CONE_BASE * a.cos(), 0.0, CONE_BASE * a.sin());
    }
    p[8] = Vector3::new(0.0, CONE_HEIGHT, 0.0);
    p
}

impl Cone {
    /// A cone standing upright at `at` on ground of height `ground`, kept inside `bounds`
    /// (x0, x1, z0, z1: its place's, `layout::place_bounds`).
    pub fn new(at: [f64; 2], ground: f64, bounds: [f64; 4]) -> Cone {
        Cone {
            x: Vector3::new(at[0], ground + COM_Y, at[1]),
            q: UnitQuaternion::identity(),
            v: Vector3::zeros(),
            w: Vector3::zeros(),
            asleep: true,
            quiet: 0.0,
            hit: false,
            bounds,
        }
    }

    /// A cone standing on its layout spot `at`, on the ground there, kept inside the
    /// spot's place (`layout::place_bounds`).
    pub fn on_spot(at: [f64; 2], terrain: &dyn Terrain) -> Cone {
        Cone::new(
            at,
            terrain.height(at[0], at[1]),
            crate::layout::place_bounds(at),
        )
    }

    /// World position of the base centre (the mesh origin).
    pub fn base_position(&self) -> Vector3<f64> {
        self.x - self.q * Vector3::new(0.0, COM_Y, 0.0)
    }

    /// Lowest point of the cone above ground (negative means sunk).
    pub fn min_height(&self) -> f64 {
        let base = self.base_position();
        sample_points()
            .iter()
            .map(|p| (base + self.q * p).y)
            .fold(f64::INFINITY, f64::min)
    }

    pub fn is_finite(&self) -> bool {
        self.x
            .iter()
            .chain(self.v.iter())
            .chain(self.w.iter())
            .all(|v| v.is_finite())
            && self.q.coords.iter().all(|v| v.is_finite())
    }

    /// Advance by `dt`. Returns contact forces on the car (world force, world point).
    pub fn step(
        &mut self,
        dt: f64,
        car: &CarKin,
        terrain: &dyn Terrain,
        car_forces: &mut Vec<(Vector3<f64>, Point3<f64>)>,
    ) {
        // Wake up when the car is near.
        let car_pos = car.pose.translation.vector;
        let near = (car_pos.x - self.x.x).hypot(car_pos.z - self.x.z) < 2.8;
        if self.asleep && !near {
            return;
        }

        let mut force = Vector3::new(0.0, -MASS * G, 0.0);
        let mut torque = Vector3::zeros();
        let base = self.base_position();

        // Ground contact at the sample points, against the terrain height under each
        // (vertical normal: the kerb faces are only a centimetre wide).
        let points = sample_points().map(|p_b| base + self.q * p_b);
        let mut ground = f64::NEG_INFINITY;
        for &p in points.iter() {
            let r = p - self.x;
            let h = terrain.height(p.x, p.z);
            ground = ground.max(h);
            if p.y < h {
                let vp = self.v + self.w.cross(&r);
                let fn_ = (K_GROUND * (h - p.y) - C_GROUND * vp.y).max(0.0);
                let vt = Vector3::new(vp.x, 0.0, vp.z);
                let vt_len = vt.norm();
                let ft = if vt_len > 1e-9 {
                    -vt / vt_len * (MU_GROUND * fn_).min(CT_GROUND * vt_len)
                } else {
                    Vector3::zeros()
                };
                let f = Vector3::new(ft.x, fn_, ft.z);
                force += f;
                torque += r.cross(&f);
            }
        }

        // Car contact: the cone against the car's outline, each piece a box from its
        // lower edge up (`CarShape::piece_y`, chassis frame), at the geometry's own points.
        if near {
            for touch in car_touches(car, base, self.q, &points) {
                let r = touch.point - self.x;
                let vp = self.v + self.w.cross(&r);
                let car_point = Point3::from(touch.point);
                let rel = vp - car.point_velocity(&car_point);
                let n = touch.normal; // pushes the cone away from the car
                let vn = rel.dot(&n);
                let fn_ = (K_CAR * touch.depth - C_CAR * vn).clamp(0.0, F_CAR_MAX);
                // Friction in the contact's tangent plane (along the flank too: a bumper
                // edge sliding up the flank drags the cone up with it).
                let vt = rel - n * vn;
                let vt_len = vt.norm();
                let ft = if vt_len > 1e-9 {
                    -vt / vt_len * (MU_CAR * fn_).min(C_CAR * vt_len)
                } else {
                    Vector3::zeros()
                };
                let f = n * fn_ + ft;
                force += f;
                torque += r.cross(&f);
                car_forces.push((-f, car_point));
                self.hit = true;
                self.asleep = false;
                self.quiet = 0.0;
            }
        }

        if self.asleep {
            return;
        }

        // Integrate (semi-implicit Euler).
        let rot = self.q.to_rotation_matrix();
        let i_world = rot * inertia() * rot.transpose();
        let i_inv = i_world.try_inverse().unwrap_or_else(Matrix3::identity);
        self.v += force / MASS * dt;
        let gyro = self.w.cross(&(i_world * self.w));
        self.w += i_inv * (torque - gyro) * dt;
        // Light air/rolling damping so a rolling cone eventually stops.
        self.v *= 1.0 - 0.05 * dt;
        self.w *= 1.0 - 0.8 * dt;
        self.x += self.v * dt;
        let wq = Quaternion::new(0.0, self.w.x, self.w.y, self.w.z);
        let dq = wq * self.q.quaternion() * (0.5 * dt);
        self.q = UnitQuaternion::from_quaternion(self.q.quaternion() + dq);

        // Keep inside its own place's walls (lot, yard or loop), from its spot in the
        // layout: 0.2 m in from each side, a light bounce off the wall (the 0.2 m and the
        // 0.3 rebound are the lot clamp's figures, kept: design choices, not measured).
        let [x0, x1, z0, z1] = self.bounds;
        let (lo_x, hi_x) = (x0 + 0.2, x1 - 0.2);
        let (lo_z, hi_z) = (z0 + 0.2, z1 - 0.2);
        if self.x.x < lo_x || self.x.x > hi_x {
            self.x.x = self.x.x.clamp(lo_x, hi_x);
            self.v.x *= -0.3;
        }
        if self.x.z < lo_z || self.x.z > hi_z {
            self.x.z = self.x.z.clamp(lo_z, hi_z);
            self.v.z *= -0.3;
        }

        // Sleep when quiet for a while.
        if self.v.norm() < 0.04 && self.w.norm() < 0.12 && self.x.y - ground < 0.4 {
            self.quiet += dt;
            if self.quiet > 0.4 && !near {
                self.asleep = true;
                self.v = Vector3::zeros();
                self.w = Vector3::zeros();
            }
        } else {
            self.quiet = 0.0;
        }
    }

    /// At rest: asleep, or moving negligibly.
    pub fn at_rest(&self) -> bool {
        self.asleep || (self.v.norm() < 0.05 && self.w.norm() < 0.2)
    }
}

/// One contact between the cone and the car: where it acts (world, on the cone), the
/// direction it pushes the cone (unit, world) and how deep the two overlap along it [m].
struct Touch {
    point: Vector3<f64>,
    normal: Vector3<f64>,
    depth: f64,
}

/// The contacts of the cone (base centre `base`, attitude `q`, sample `points` in world)
/// with the car's outline: per piece, every rim point or the tip inside the piece's box
/// (pushed out through its nearest face, a side or the underside), and the deepest point of the box's lower edges
/// inside the cone's flank. Pieces are boxes in the chassis frame from their lower edge
/// (`piece_y.0`) to their top, with vertical sides.
fn car_touches(
    car: &CarKin,
    base: Vector3<f64>,
    q: UnitQuaternion<f64>,
    points: &[Vector3<f64>; 9],
) -> Vec<Touch> {
    let mut out = Vec::new();
    let inv = car.pose.inverse();
    let b = inv.transform_point(&Point3::from(base)).coords;
    // Far from every piece: no contact (the cone's points are all within its height of
    // its base centre).
    let reach = |piece: &(f64, f64, f64, f64, f64)| {
        let dx = (piece.0 - b.x).max(b.x - piece.1).max(0.0);
        let dz = (piece.2 - b.z).max(b.z - piece.3).max(0.0);
        dx.hypot(dz) <= CONE_HEIGHT
    };
    if !car.shape.pieces.iter().any(reach) {
        return out;
    }
    let u = inv.rotation * (q * Vector3::y());
    let pts = points.map(|p| inv.transform_point(&Point3::from(p)).coords);
    let to_world = |p: Vector3<f64>, n: Vector3<f64>, depth: f64| Touch {
        point: car.pose.transform_point(&Point3::from(p)).coords,
        normal: car.pose.rotation * n,
        depth,
    };
    for (piece, &(y_lo, y_hi)) in car.shape.pieces.iter().zip(car.shape.piece_y.iter()) {
        if !reach(piece) {
            continue;
        }
        let (x0, x1, z0, z1, _) = *piece;
        // A rim point or the tip inside the box: out through its nearest face, a side or
        // the underside (a cone tipping under a bumper is pressed down by it).
        for p in &pts {
            if p.x > x0 && p.x < x1 && p.z > z0 && p.z < z1 && p.y > y_lo && p.y < y_hi {
                let faces = [
                    (p.x - x0, Vector3::new(-1.0, 0.0, 0.0)),
                    (x1 - p.x, Vector3::new(1.0, 0.0, 0.0)),
                    (p.z - z0, Vector3::new(0.0, 0.0, -1.0)),
                    (z1 - p.z, Vector3::new(0.0, 0.0, 1.0)),
                    (p.y - y_lo, Vector3::new(0.0, -1.0, 0.0)),
                ];
                let (depth, n) = faces
                    .into_iter()
                    .fold(faces[0], |a, f| if f.0 < a.0 { f } else { a });
                out.push(to_world(*p, n, depth));
            }
        }
        // The lower edges against the flank: the deepest point of each, the deepest edge.
        let c = [
            Vector3::new(x0, y_lo, z0),
            Vector3::new(x1, y_lo, z0),
            Vector3::new(x1, y_lo, z1),
            Vector3::new(x0, y_lo, z1),
        ];
        let mut best: Option<(f64, Vector3<f64>, Vector3<f64>)> = None;
        for k in 0..4 {
            if let Some((depth, p, n)) = edge_in_flank(c[k], c[(k + 1) % 4], b, u) {
                if best.is_none_or(|x| depth > x.0) {
                    best = Some((depth, p, n));
                }
            }
        }
        if let Some((depth, p, n)) = best {
            out.push(to_world(p, n, depth));
        }
    }
    out
}

/// The point of the segment `p0`-`p1` deepest inside the cone's flank (base centre `b`,
/// unit axis `u`, all in one frame), if it is inside: its depth below the flank (along the
/// flank's normal) [m], the point, and the direction the flank is pushed (minus its outward
/// normal there). Only the flank: the base and the tip meet the car through the sample
/// points.
fn edge_in_flank(
    p0: Vector3<f64>,
    p1: Vector3<f64>,
    b: Vector3<f64>,
    u: Vector3<f64>,
) -> Option<(f64, Vector3<f64>, Vector3<f64>)> {
    let tan_a = CONE_BASE / CONE_HEIGHT;
    let (sin_a, cos_a) = tan_a.atan().sin_cos();
    // Depth below the flank of a point at axial height `a` and distance `rho` from the axis.
    let depth = |rho: f64, a: f64| (CONE_BASE - rho) * cos_a - a * sin_a;
    let len = (p1 - p0).norm();
    if len < 1e-9 {
        return None;
    }
    let e = (p1 - p0) / len;
    let w0 = p0 - b;
    let eu = e.dot(&u);
    let q0 = w0 - u * w0.dot(&u);
    let f = e - u * eu;
    // The depth along the edge is concave (a linear term minus a distance to a line):
    // its maximum is where (A t + bb) / rho(t) = k, or at an end.
    let (aa, bb, cc) = (f.dot(&f), q0.dot(&f), q0.dot(&q0));
    let k = -tan_a * eu;
    let mut ts = [0.0, len, 0.0];
    if aa > 1e-12 && k * k < aa {
        let m = (cc - bb * bb / aa).max(0.0).sqrt();
        let tau = k * m / (aa * (aa - k * k)).sqrt();
        ts[2] = (tau - bb / aa).clamp(0.0, len);
    }
    let mut best: Option<(f64, Vector3<f64>, Vector3<f64>)> = None;
    for t in ts {
        let w = w0 + e * t;
        let a = w.dot(&u);
        let radial = w - u * a;
        let rho = radial.norm();
        let d = depth(rho, a);
        if a < 0.0 || a > CONE_HEIGHT || d <= 0.0 || rho < 1e-6 {
            continue;
        }
        if best.is_none_or(|x| d > x.0) {
            let n_out = radial / rho * cos_a + u * sin_a;
            best = Some((d, b + w, -n_out));
        }
    }
    best
}
