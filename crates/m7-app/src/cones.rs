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
/// a restitution exp(-pi z / sqrt(1 - z^2)) = 0.26 and half a period of 22 ms while the
/// wall stays below its fold load (`F_FOLD`): inside the 0.2-0.5 estimated for a hollow
/// PVC cone against a steel or plastic bumper (estimate, no measured figure found), so
/// the damping is kept, not set from a target. A harder hit folds the wall: that work
/// is lost and the restitution falls towards nothing (measured, square hits: the cone
/// leaves at 1.23-1.36 x the car's speed at 20 km/h, 0.95-1.21 x at 40, 1.00-1.02 x at
/// 60 km/h where it is met low enough to be pushed ahead).
const K_CAR: f64 = 3.0e4;
const C_CAR: f64 = 150.0;
/// PVC on painted steel or plastic (estimate: dry polymer-on-paint friction, 0.3-0.4).
const MU_CAR: f64 = 0.3;
/// The load at which the cone's hollow wall folds [N]: the sum of the car's springs on it
/// never passes it, the overlap past it being plastic (`Cone::fold`). The classical
/// buckling load of a thin conical shell, 2 pi E t^2 cos^2 a / sqrt(3 (1 - nu^2)), with
/// a = 18.8 deg (the half angle), a flexible PVC wall of E = 25 MPa (estimate: the middle
/// of 10-50 MPa for plasticised PVC) and t = 3 mm (estimate for a 0.5 m cone),
/// nu = 0.45: 819 N. An upper bound: real shells fold below the classical load, and a
/// side load (a bumper on the flank, a car over a lying cone) folds it sooner. The
/// figure spans 330-2900 N over those estimates' ranges.
const F_FOLD: f64 = 819.0;
/// The cone's wall thickness [m] (the estimate `F_FOLD` is figured with).
#[cfg(test)]
const WALL: f64 = 0.003;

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
    /// How far its wall is folded in by the car [m] (`F_FOLD`): taken off every car
    /// contact's depth, so the spring only gives back what is left past the fold. Back to
    /// nothing once the car is off it (the flexible PVC springs back between contacts).
    fold: f64,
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
            fold: 0.0,
        }
    }

    /// A cone standing upright at `at` on a road scene's ground of height `ground` (the
    /// coast road's route hints): no walls hold it (the car meets it through the same
    /// geometric contact as anywhere, in the car's own frame, so the road's height needs
    /// no test of its own).
    pub fn on_road(at: [f64; 2], ground: f64) -> Cone {
        Cone::new(
            at,
            ground,
            [
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
            ],
        )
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
            let touches = car_touches(car, base, self.q, &points);
            // The wall is elastic-plastic: where the springs' sum would pass the load it
            // folds at (`F_FOLD`), the fold grows until it is that load. The overlap past
            // it is plastic and its work is lost; on the way out the springs give back
            // only what is left past the fold (at most F_FOLD^2 / 2K, 11 J). Damping acts
            // on top, the sum never above the fold load.
            // (At most 50 contacts: five pieces, nine points and one edge each.)
            let n_touch = touches.len().min(50);
            let springs = |fold: f64| -> f64 {
                touches[..n_touch]
                    .iter()
                    .map(|t| K_CAR * (t.depth - fold).max(0.0))
                    .sum()
            };
            if n_touch == 0 {
                self.fold = 0.0;
            } else if springs(self.fold) > F_FOLD {
                // The sum falls as the fold grows: bisect for the fold that holds it at
                // the load (to well under a micrometre).
                let deepest = touches.iter().fold(self.fold, |a, t| a.max(t.depth));
                let (mut lo, mut hi) = (self.fold, deepest);
                for _ in 0..30 {
                    let mid = 0.5 * (lo + hi);
                    if springs(mid) > F_FOLD {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                self.fold = hi;
            }
            let mut normal = [0.0; 50];
            let mut sum = 0.0;
            for (touch, f) in touches.iter().zip(normal.iter_mut()) {
                let d = touch.depth - self.fold;
                if d > 0.0 {
                    let r = touch.point - self.x;
                    let rel =
                        self.v + self.w.cross(&r) - car.point_velocity(&Point3::from(touch.point));
                    *f = (K_CAR * d - C_CAR * rel.dot(&touch.normal)).max(0.0);
                    sum += *f;
                }
            }
            let scale = if sum > F_FOLD { F_FOLD / sum } else { 1.0 };
            for (touch, fn_) in touches.iter().zip(&normal[..n_touch]) {
                let fn_ = fn_ * scale;
                let r = touch.point - self.x;
                let vp = self.v + self.w.cross(&r);
                let car_point = Point3::from(touch.point);
                let rel = vp - car.point_velocity(&car_point);
                let n = touch.normal; // pushes the cone away from the car
                let vn = rel.dot(&n);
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
        // layout (none for a cone on a road scene, `Cone::on_road`): 0.2 m in from each
        // side, a light bounce off the wall (the 0.2 m and the 0.3 rebound are the lot
        // clamp's figures, kept: design choices, not measured).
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

    /// How far the cone sits inside the car's outline beyond what its wall could fold
    /// (`fold_room`) at its deepest contact now [m]: overlap no crushing accounts for (a
    /// measure for the tests: `sim::tests::cone_hit_square_figures`).
    #[cfg(test)]
    pub(crate) fn overlap_past_fold(&self, car: &CarKin) -> f64 {
        let base = self.base_position();
        let points = sample_points().map(|p_b| base + self.q * p_b);
        car_touches(car, base, self.q, &points)
            .iter()
            .max_by(|a, b| a.depth.total_cmp(&b.depth))
            .map_or(0.0, |t| {
                (t.depth - fold_room(base, self.q * Vector3::y(), t)).max(0.0)
            })
    }

    /// At rest: asleep, or moving negligibly.
    pub fn at_rest(&self) -> bool {
        self.asleep || (self.v.norm() < 0.05 && self.w.norm() < 0.2)
    }
}

/// How far the cone's wall could fold in at `touch` [m] (base centre `base`, unit axis
/// `u`, world): the cone's depth along the push from where the push meets its undeformed
/// surface (the chord of the solid cone along the contact normal), less the two walls
/// folded onto each other (`WALL` each). Pushed square at 0.3 m up, 0.13 m; pressed down
/// from the tip, 0.49 m. The heavy base is taken as folding with the shell (assumed),
/// which gives more room near the ground, not less. (The model does not stop the fold
/// there: `F_FOLD` holds the load whatever the fold; the tests measure what passes it.)
#[cfg(test)]
fn fold_room(base: Vector3<f64>, u: Vector3<f64>, touch: &Touch) -> f64 {
    let inside = |t: f64| {
        let w = touch.surface + touch.normal * t - base;
        let a = w.dot(&u);
        let rho = (w - u * a).norm();
        (-1e-3..=CONE_HEIGHT + 1e-3).contains(&a)
            && rho <= CONE_BASE * (1.0 - a / CONE_HEIGHT) + 1e-3
    };
    // March along the push in 2 mm steps (the cone is convex: one stretch inside), then
    // halve the last step to well under a millimetre.
    const STEP: f64 = 0.002;
    let mut last_in = None;
    let mut t = 0.0;
    while t <= 2.0 * CONE_HEIGHT {
        if inside(t) {
            last_in = Some(t);
        } else if last_in.is_some() {
            break;
        }
        t += STEP;
    }
    let Some(mut lo) = last_in else {
        return 0.0;
    };
    let mut hi = lo + STEP;
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        if inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo - 2.0 * WALL).max(0.0)
}

/// One contact between the cone and the car: where it acts (world, on the cone), the
/// direction it pushes the cone (unit, world) and how deep the two overlap along it [m].
struct Touch {
    point: Vector3<f64>,
    normal: Vector3<f64>,
    depth: f64,
    /// Where the push meets the cone's undeformed surface (world): the cone's own point
    /// for a rim point or the tip in a piece, the flank behind the car's edge for an edge
    /// (for the tests' measure of an overlap no folding explains, `fold_room`).
    #[cfg(test)]
    surface: Vector3<f64>,
}

/// The contacts of the cone (base centre `base`, attitude `q`, sample `points` in world)
/// with the car's outline: per piece, every rim point or the tip inside the piece (pushed
/// out through its nearest face, a side or the underside), and the deepest point of the
/// piece's lower edges inside the cone's flank. Pieces are boxes in the chassis frame with
/// vertical sides, up to their top (`piece_y.1`); their lower edge is `piece_y.0`, and
/// ahead of the front wheels' front (the front wheel pieces' `x1`) the front lower edge,
/// the fifth figure (`contact::CAR_PIECES`): a front apron above the sills, with a step
/// down to the sills' level behind it.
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
    // (`edge`: `p` is the car's edge inside the cone, the flank `depth` behind it along
    // the push; otherwise `p` is the cone's own point.)
    let to_world = |p: Vector3<f64>, n: Vector3<f64>, depth: f64, _edge: bool| Touch {
        point: car.pose.transform_point(&Point3::from(p)).coords,
        normal: car.pose.rotation * n,
        depth,
        #[cfg(test)]
        surface: car
            .pose
            .transform_point(&Point3::from(if _edge { p - n * depth } else { p }))
            .coords,
    };
    let x_front = car.shape.pieces[1].1.max(car.shape.pieces[2].1);
    for (piece, &(y_lo, y_hi)) in car.shape.pieces.iter().zip(car.shape.piece_y.iter()) {
        if !reach(piece) {
            continue;
        }
        let (x0, x1, z0, z1, front) = *piece;
        // The part ahead of the front wheels, if the piece reaches there, has its lower
        // edge at `front` (never below the piece's own).
        let x_ov = x_front.clamp(x0, x1);
        let y_front = front.max(y_lo);
        let lower = |x: f64| if x > x_ov { y_front } else { y_lo };
        // A rim point or the tip inside the piece: out through its nearest face, a side
        // or the underside (a cone tipping under a bumper is pressed down by it).
        for p in &pts {
            if p.x > x0 && p.x < x1 && p.z > z0 && p.z < z1 && p.y > lower(p.x) && p.y < y_hi {
                let faces = [
                    (p.x - x0, Vector3::new(-1.0, 0.0, 0.0)),
                    (x1 - p.x, Vector3::new(1.0, 0.0, 0.0)),
                    (p.z - z0, Vector3::new(0.0, 0.0, -1.0)),
                    (z1 - p.z, Vector3::new(0.0, 0.0, 1.0)),
                    (p.y - lower(p.x), Vector3::new(0.0, -1.0, 0.0)),
                ];
                let (depth, n) = faces
                    .into_iter()
                    .fold(faces[0], |a, f| if f.0 < a.0 { f } else { a });
                out.push(to_world(*p, n, depth, false));
            }
        }
        // The lower edges against the flank: the deepest point of each, the deepest edge.
        // Behind the front part: the rear edge, the sides and the step's lower edge at
        // `y_lo`; ahead: the sides and the front edge at `y_front`.
        let at = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
        let (y_ahead, step) = if x_ov < x1 && y_front > y_lo {
            (y_front, Some((at(x_ov, y_lo, z0), at(x_ov, y_lo, z1))))
        } else {
            (y_lo, None)
        };
        let edges = [
            (at(x0, y_lo, z1), at(x0, y_lo, z0)),
            (at(x0, y_lo, z0), at(x_ov, y_lo, z0)),
            (at(x0, y_lo, z1), at(x_ov, y_lo, z1)),
            (at(x_ov, y_ahead, z0), at(x1, y_ahead, z0)),
            (at(x_ov, y_ahead, z1), at(x1, y_ahead, z1)),
            (at(x1, y_ahead, z0), at(x1, y_ahead, z1)),
        ];
        let mut best: Option<(f64, Vector3<f64>, Vector3<f64>)> = None;
        for (p0, p1) in edges.into_iter().chain(step) {
            if let Some((depth, p, n)) = edge_in_flank(p0, p1, b, u) {
                if best.is_none_or(|x| depth > x.0) {
                    best = Some((depth, p, n));
                }
            }
        }
        if let Some((depth, p, n)) = best {
            out.push(to_world(p, n, depth, true));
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

#[cfg(test)]
mod tests {
    use crate::cars::CarKind;
    use crate::shaping::RawInput;
    use crate::sim::Sim;
    use bevy::prelude::Vec3;
    use m7_physics::nalgebra::Point3;

    /// The lowest point of a car's drawn body ahead of its front wheels (the front wheel
    /// pieces' front, `CarShape`) across the middle 0.8 m of its width (where a cone met
    /// nose-on touches: wider than the cone's 0.34 m base, inside every car's wheel arches
    /// and skirts), on the settled car with the body where `car_view` places it: in the
    /// chassis frame and in the model's own frame (the vehicle models'; the roadster's is
    /// drawn in the chassis frame) [m].
    pub(crate) fn drawn_front_edge(kind: CarKind) -> (f64, f64) {
        let mut sim = Sim::new();
        sim.set_car(kind);
        for _ in 0..1500 {
            sim.tick(&RawInput {
                brake: 1.0,
                ..Default::default()
            });
        }
        let car = &sim.car;
        let pose = car.chassis_pose();
        let centre = |i: usize| {
            let p =
                pose.inverse_transform_point(&Point3::from(car.wheel_pose(i).translation.vector));
            Vec3::new(p.x as f32, p.y as f32, p.z as f32)
        };
        let (pos, offset): (Vec<Vec3>, Vec3) = match kind.def().body {
            crate::car_view::Body::Own(_) => (
                crate::car_view::body_builder([centre(2), centre(3)])
                    .pos
                    .iter()
                    .map(|p| Vec3::from(*p))
                    .collect(),
                Vec3::ZERO,
            ),
            crate::car_view::Body::Vehicle(vk, cabin) => {
                let sp = crate::vehicles::spec(vk);
                let phys: Vec3 = (0..4).map(centre).sum::<Vec3>() / 4.0;
                let model: Vec3 = sp.wheel_centres().iter().sum::<Vec3>() / 4.0;
                let offset = Vec3::new(phys.x - model.x, phys.y - model.y, 0.0);
                let (vm, _) = (cabin.build)(vk, 0, offset);
                (vm.body.pos.iter().map(|p| Vec3::from(*p)).collect(), offset)
            }
        };
        let shape = kind.shape();
        let ahead = shape.pieces[1].1.max(shape.pieces[2].1) as f32;
        let low = pos
            .iter()
            .map(|p| *p + offset)
            .filter(|p| p.x > ahead && p.z.abs() < 0.4)
            .fold(f32::MAX, |a, p| a.min(p.y));
        (low as f64, (low - offset.y) as f64)
    }

    /// Each car's front lower edge (the fifth figure of its body piece) is its drawn
    /// body's (`drawn_front_edge`), within 5 mm (the settled car against the figures the
    /// outline is built from).
    #[test]
    fn front_lower_edges_are_the_drawn_bodies() {
        let mut off = Vec::new();
        for k in CarKind::ALL {
            let (y, model) = drawn_front_edge(k);
            let sh = k.shape();
            eprintln!(
                "{k:?}: drawn front lower edge {y:.3} m (model frame {model:.3}); outline {:.3}, \
                 sills {:.3}",
                sh.pieces[0].4, sh.piece_y[0].0
            );
            if (sh.pieces[0].4 - y).abs() > 0.005 {
                off.push(format!("{k:?}: {:.3} vs drawn {y:.3}", sh.pieces[0].4));
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }
}
