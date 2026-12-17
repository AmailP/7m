//! Knockable traffic cones: small app-side rigid bodies (semi-implicit Euler at the physics
//! rate) with penalty contact against the ground and the car footprint. The car gets the
//! equal and opposite force through `add_external_force`.

use crate::contact::{rect_closest, CarKin};
use crate::layout::{LOT_HALF_X, LOT_HALF_Z};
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
const K_CAR: f64 = 3.0e4;
const C_CAR: f64 = 150.0;
const MU_CAR: f64 = 0.3;
const R_CAR: f64 = 0.17; // cone radius as seen by the car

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
    /// Standing on a road scene (the coast road's route hints, `Cone::on_road`): the car
    /// meets it by its height above the ground under it, and no lot wall holds it. The
    /// lot's cones keep their world-height test and walls as they were.
    on_road: bool,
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
    /// A cone standing upright at `at` on ground of height `ground`.
    pub fn new(at: [f64; 2], ground: f64) -> Cone {
        Cone {
            x: Vector3::new(at[0], ground + COM_Y, at[1]),
            q: UnitQuaternion::identity(),
            v: Vector3::zeros(),
            w: Vector3::zeros(),
            asleep: true,
            quiet: 0.0,
            hit: false,
            on_road: false,
        }
    }

    /// A cone standing upright at `at` on a road scene's ground of height `ground`.
    pub fn on_road(at: [f64; 2], ground: f64) -> Cone {
        Cone {
            on_road: true,
            ..Cone::new(at, ground)
        }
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
        let mut ground = f64::NEG_INFINITY;
        for p_b in sample_points().iter() {
            let r = self.q * (p_b - Vector3::new(0.0, COM_Y, 0.0));
            let p = base + self.q * p_b;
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

        // Car contact: the cone is a vertical circle of radius R_CAR against each footprint
        // piece, acting at mid-height of the cone if it is below the car's body top.
        // (The lot's ground is at height 0; a road scene's at its own height.)
        let up = if self.on_road {
            self.x.y - ground
        } else {
            self.x.y
        };
        if near && up < 0.9 {
            for piece in &car.shape.pieces {
                let lc = car.to_local2([self.x.x, self.x.z], piece.4);
                let (q, nrm, dist) = rect_closest(piece, lc);
                let depth = R_CAR - dist;
                if depth > 0.0 {
                    let n = car.dir_to_world(nrm[0], nrm[1]); // pushes the cone away from the car
                    let car_point = car.to_world(q[0], piece.4, q[1]);
                    let vc = car.point_velocity(&car_point);
                    let rel = self.v - vc;
                    let vn = rel.dot(&n);
                    let fn_ = (K_CAR * depth - C_CAR * vn).clamp(0.0, 2000.0);
                    let mut vt = rel - n * vn;
                    vt.y = 0.0; // the car's sides are vertical: no vertical friction
                    let vt_len = vt.norm();
                    let ft = if vt_len > 1e-9 {
                        -vt / vt_len * (MU_CAR * fn_).min(C_CAR * vt_len)
                    } else {
                        Vector3::zeros()
                    };
                    // A bumper hit lifts the cone a little as well (sloped nose / tyre).
                    let f = n * fn_ + ft + Vector3::new(0.0, 0.15 * fn_, 0.0);
                    // Act slightly above the CoM: the base friction does the tipping, and the
                    // light cone does not get an unphysical spin from a stiff penalty lever.
                    let r = Vector3::new(0.0, 0.04, 0.0);
                    force += f;
                    torque += r.cross(&f);
                    car_forces.push((-f, Point3::new(car_point.x, car_point.y, car_point.z)));
                    self.hit = true;
                    self.asleep = false;
                    self.quiet = 0.0;
                }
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
        let wn = self.w.norm();
        if wn > 40.0 {
            self.w *= 40.0 / wn;
        }
        self.x += self.v * dt;
        let wq = Quaternion::new(0.0, self.w.x, self.w.y, self.w.z);
        let dq = wq * self.q.quaternion() * (0.5 * dt);
        self.q = UnitQuaternion::from_quaternion(self.q.quaternion() + dq);

        // Keep inside the lot walls (the lot's cones).
        let lim_x = LOT_HALF_X - 0.2;
        let lim_z = LOT_HALF_Z - 0.2;
        if !self.on_road && self.x.x.abs() > lim_x {
            self.x.x = self.x.x.clamp(-lim_x, lim_x);
            self.v.x *= -0.3;
        }
        if !self.on_road && self.x.z.abs() > lim_z {
            self.x.z = self.x.z.clamp(-lim_z, lim_z);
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
