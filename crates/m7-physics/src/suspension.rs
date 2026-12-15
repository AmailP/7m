//! Generic linkage suspension: a rigid unsprung assembly located relative to the chassis by
//! pin-ended massless links, with `n_links + n_coords = 6`. The suspension kinds in
//! [`crate::axle`] build the assemblies, e.g.:
//!
//! * Double-wishbone corner: 5 links (2 lower wishbone legs, 2 upper wishbone legs, tie
//!   rod whose inner end moves with the rack), 1 generalised coordinate (wheel travel).
//! * de Dion axle: 4 links (2 A-frame legs to the tube centre, 2 radius arms), 2
//!   generalised coordinates (left and right wheel travel, i.e. heave and roll).
//!
//! Every constraint row is a unit force direction acting between a chassis pickup and a
//! point of the assembly. Two kinds of row:
//!
//! * a link ([`LinkDef::line`] `None`): a massless pin-ended link of fixed length, one row
//!   along the link;
//! * a plane row ([`LineRow`]): the chassis point is held in a plane fixed to the assembly
//!   (through an assembly point, normal fixed in the assembly). Two plane rows with the
//!   same point and two normals perpendicular to one axis hold the chassis point on that
//!   assembly axis: a strut top mount on the strut's axis, free to slide along it and to
//!   rotate about it (MacPherson). One plane row alone locates the assembly in one
//!   direction at the chassis point (a leaf axle's lateral location at the eyes).
//!
//! `n_links` counts rows of both kinds.
//!
//! A generalised coordinate is the chassis-Y displacement of a wheel centre from design.
//! Every quantity here is in the chassis frame; the assembly pose is the position of its
//! CG and its rotation relative to its design orientation.
//!
//! Per evaluation: (1) Newton on link lengths + driver equations for the pose (warm
//! started), (2) the same Jacobian gives the relative twist, (3) a 6x6 Newton–Euler solve
//! with unknowns = link axial forces + generalised accelerations. Because that solve is
//! linear in the chassis acceleration, its response to each chassis acceleration component
//! is returned too, so the car can close the chassis/assembly algebraic loop exactly.

use nalgebra::{Matrix3, Matrix6, UnitQuaternion, Vector3, Vector6};

pub const MAX_LINKS: usize = 5;
pub const MAX_COORDS: usize = 2;

/// One massless pin-ended link.
#[derive(Clone, Copy, Debug)]
pub struct LinkDef {
    /// Index of the chassis pickup (frame node) the link's chassis end is attached to.
    pub pickup: usize,
    /// Offset of the chassis end from that pickup (chassis frame), e.g. rack end.
    pub offset: Vector3<f64>,
    /// Chassis end translates with the steering rack (along chassis +Z).
    pub rack: bool,
    /// Assembly end, relative to the assembly CG at design (chassis axes).
    pub body: Vector3<f64>,
    /// Link length (from design geometry); unused by a plane row.
    pub length: f64,
    /// A plane row instead of a link (see the module header).
    pub line: Option<LineRow>,
}

/// A plane row: the chassis end (pickup + offset) is held in the plane through the
/// assembly point `point` with normal `normal` (both fixed in the assembly). Residual
/// `n·(p + R a − c)`, Jacobian row `[n, (c − p) × n]`: a force along `n` acting at the
/// chassis point, on the assembly at its coincident point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineRow {
    /// Assembly point on the plane, relative to the assembly CG at design (chassis axes).
    pub point: Vector3<f64>,
    /// Unit plane normal in design orientation (chassis axes).
    pub normal: Vector3<f64>,
}

/// A rigid unsprung assembly located by links.
#[derive(Clone, Debug)]
pub struct AssemblyDef {
    pub n_links: usize,
    pub links: [LinkDef; MAX_LINKS],
    pub n_coords: usize,
    /// Wheel centres relative to the assembly CG at design (one per coordinate).
    pub wheel: [Vector3<f64>; MAX_COORDS],
    /// Design wheel-centre heights (chassis Y).
    pub wheel_y0: [f64; MAX_COORDS],
    /// Design CG position (chassis frame).
    pub cg0: Vector3<f64>,
    pub mass: f64,
    /// Inertia about the CG in design orientation (chassis axes).
    pub inertia: Matrix3<f64>,
}

/// Assembly pose relative to the chassis.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub p: Vector3<f64>,
    pub q: UnitQuaternion<f64>,
}

/// Chassis-side kinematic input for one assembly: link chassis ends and their
/// velocities/accelerations relative to the chassis frame (flex + rack).
#[derive(Clone, Copy, Debug)]
pub struct ChassisEnds {
    pub pos: [Vector3<f64>; MAX_LINKS],
    pub vel: [Vector3<f64>; MAX_LINKS],
    pub acc: [Vector3<f64>; MAX_LINKS],
}

impl Default for ChassisEnds {
    fn default() -> Self {
        ChassisEnds { pos: [Vector3::zeros(); MAX_LINKS], vel: [Vector3::zeros(); MAX_LINKS], acc: [Vector3::zeros(); MAX_LINKS] }
    }
}

/// Position + velocity kinematics of an assembly.
#[derive(Clone, Copy, Debug)]
pub struct Kinematics {
    pub pose: Pose,
    pub rot: Matrix3<f64>,
    /// Link assembly ends relative to the CG (chassis axes); for a plane row the assembly
    /// point coincident with the chassis point.
    pub r: [Vector3<f64>; MAX_LINKS],
    /// Unit row directions: link chassis end → assembly end; a plane row's normal.
    pub u: [Vector3<f64>; MAX_LINKS],
    /// Link lengths (1 for a plane row).
    pub len: [f64; MAX_LINKS],
    /// Relative velocity of the link vector (assembly end − chassis end); for a plane row
    /// the velocity of the coincident assembly point relative to the chassis point.
    pub ddot: [Vector3<f64>; MAX_LINKS],
    /// Wheel centres relative to the CG (chassis axes).
    pub rw: [Vector3<f64>; MAX_COORDS],
    /// Constraint Jacobian rows: links, then drivers; columns (v, ω).
    pub jac: Matrix6<f64>,
    pub jac_inv: Matrix6<f64>,
    /// Relative linear velocity of the CG and relative angular velocity.
    pub v: Vector3<f64>,
    pub w: Vector3<f64>,
    /// Newton iterations used.
    pub iterations: usize,
    /// False when the linkage has no regular pose at these coordinates (see `solve_pose`)
    /// or its Jacobian is singular there; `jac_inv` and the velocities are then zero.
    pub ok: bool,
}

impl Kinematics {
    /// Placeholder for an unused assembly slot (`ok` false, everything zero).
    pub fn empty() -> Kinematics {
        Kinematics {
            pose: Pose { p: Vector3::zeros(), q: UnitQuaternion::identity() },
            rot: Matrix3::identity(),
            r: [Vector3::zeros(); MAX_LINKS],
            u: [Vector3::zeros(); MAX_LINKS],
            len: [0.0; MAX_LINKS],
            ddot: [Vector3::zeros(); MAX_LINKS],
            rw: [Vector3::zeros(); MAX_COORDS],
            jac: Matrix6::zeros(),
            jac_inv: Matrix6::zeros(),
            v: Vector3::zeros(),
            w: Vector3::zeros(),
            iterations: 0,
            ok: false,
        }
    }
}

impl AssemblyDef {
    pub fn design_pose(&self) -> Pose {
        Pose { p: self.cg0, q: UnitQuaternion::identity() }
    }

    fn rows(&self, p: &Vector3<f64>, rot: &Matrix3<f64>, ends: &ChassisEnds) -> (Matrix6<f64>, Vector6<f64>) {
        let mut jac = Matrix6::zeros();
        let mut res = Vector6::zeros();
        for k in 0..self.n_links {
            let l = &self.links[k];
            if let Some(ln) = &l.line {
                let n = rot * ln.normal;
                let rc = ends.pos[k] - p;
                let rn = rc.cross(&n);
                for c in 0..3 {
                    jac[(k, c)] = n[c];
                    jac[(k, 3 + c)] = rn[c];
                }
                res[k] = n.dot(&(p + rot * ln.point - ends.pos[k]));
                continue;
            }
            let r = rot * l.body;
            let d = p + r - ends.pos[k];
            let n = d.norm();
            let u = d / n;
            let ru = r.cross(&u);
            for c in 0..3 {
                jac[(k, c)] = u[c];
                jac[(k, 3 + c)] = ru[c];
            }
            res[k] = n - l.length;
        }
        for j in 0..self.n_coords {
            let row = self.n_links + j;
            let rw = rot * self.wheel[j];
            // d/dθ of (rw).y = (ω × rw).y = (rw × ŷ)·ω
            let c = rw.cross(&Vector3::y());
            jac[(row, 1)] = 1.0;
            for a in 0..3 {
                jac[(row, 3 + a)] = c[a];
            }
            res[row] = p.y + rw.y; // minus target, applied by caller
        }
        (jac, res)
    }

    /// Newton-solve the pose for coordinates `s`, warm-started from `pose`. Returns the
    /// iterations used, or None when the linkage has no pose there (singular Jacobian, no
    /// convergence in 30 iterations, or a non-finite input): travel beyond the linkage's
    /// kinematic limit. `pose` is then left at the last iterate.
    pub fn solve_pose(&self, ends: &ChassisEnds, s: &[f64; MAX_COORDS], pose: &mut Pose) -> Option<usize> {
        let mut it = 0;
        let mut converged = false;
        while it < 30 {
            let rot = pose.q.to_rotation_matrix().into_inner();
            let (jac, mut res) = self.rows(&pose.p, &rot, ends);
            for j in 0..self.n_coords {
                res[self.n_links + j] -= self.wheel_y0[j] + s[j];
            }
            if !res.iter().all(|v| v.is_finite()) {
                break;
            }
            if res.amax() < 1e-13 {
                converged = true;
                break;
            }
            let Some(delta) = jac.lu().solve(&(-res)).filter(|d| d.iter().all(|v| v.is_finite())) else { break };
            pose.p += Vector3::new(delta[0], delta[1], delta[2]);
            let dq = UnitQuaternion::from_scaled_axis(Vector3::new(delta[3], delta[4], delta[5]));
            pose.q = dq * pose.q;
            it += 1;
        }
        pose.q.renormalize();
        if !converged {
            // Round-off can keep the residual just above 1e-13 at a regular pose.
            let rot = pose.q.to_rotation_matrix().into_inner();
            let (_, mut res) = self.rows(&pose.p, &rot, ends);
            for j in 0..self.n_coords {
                res[self.n_links + j] -= self.wheel_y0[j] + s[j];
            }
            converged = res.iter().all(|v| v.is_finite()) && res.amax() < 1e-9;
        }
        converged.then_some(it)
    }

    /// Full position + velocity kinematics. `sdot` generalised velocities.
    pub fn kinematics(
        &self,
        ends: &ChassisEnds,
        s: &[f64; MAX_COORDS],
        sdot: &[f64; MAX_COORDS],
        pose: &mut Pose,
    ) -> Kinematics {
        let solved = self.solve_pose(ends, s, pose);
        let iterations = solved.unwrap_or(30);
        let rot = pose.q.to_rotation_matrix().into_inner();
        let (jac, _) = self.rows(&pose.p, &rot, ends);
        let inv = if solved.is_some() { jac.try_inverse().filter(|m| m.iter().all(|v| v.is_finite())) } else { None };
        let ok = inv.is_some();
        let jac_inv = inv.unwrap_or_else(Matrix6::zeros);
        let mut rhs = Vector6::zeros();
        let mut r = [Vector3::zeros(); MAX_LINKS];
        let mut u = [Vector3::zeros(); MAX_LINKS];
        let mut len = [0.0; MAX_LINKS];
        for k in 0..self.n_links {
            if let Some(ln) = &self.links[k].line {
                // Plane row: the assembly point coincident with the chassis point.
                r[k] = ends.pos[k] - pose.p;
                u[k] = rot * ln.normal;
                len[k] = 1.0;
                rhs[k] = u[k].dot(&ends.vel[k]);
                continue;
            }
            r[k] = rot * self.links[k].body;
            let d = pose.p + r[k] - ends.pos[k];
            len[k] = d.norm();
            u[k] = d / len[k];
            rhs[k] = u[k].dot(&ends.vel[k]);
        }
        let mut rw = [Vector3::zeros(); MAX_COORDS];
        for j in 0..self.n_coords {
            rw[j] = rot * self.wheel[j];
            rhs[self.n_links + j] = sdot[j];
        }
        let tw = jac_inv * rhs;
        let v = Vector3::new(tw[0], tw[1], tw[2]);
        let w = Vector3::new(tw[3], tw[4], tw[5]);
        let mut ddot = [Vector3::zeros(); MAX_LINKS];
        for k in 0..self.n_links {
            ddot[k] = v + w.cross(&r[k]) - ends.vel[k];
        }
        Kinematics { pose: *pose, rot, r, u, len, ddot, rw, jac, jac_inv, v, w, iterations, ok }
    }

    /// Twist (v, ω) of the assembly per unit rate of each generalised coordinate.
    pub fn coordinate_twists(&self, k: &Kinematics) -> [Vector6<f64>; MAX_COORDS] {
        let mut out = [Vector6::zeros(); MAX_COORDS];
        for j in 0..self.n_coords {
            out[j] = k.jac_inv.column(self.n_links + j).into_owned();
        }
        out
    }

    /// Inertia tensor at the current pose (chassis axes).
    pub fn inertia_at(&self, k: &Kinematics) -> Matrix3<f64> {
        k.rot * self.inertia * k.rot.transpose()
    }
}

/// Result of the assembly Newton–Euler solve. Unknown vector x = [λ (links); s̈ (coords)];
/// `x = x0 + x1 · a_c` where `a_c = (a_cg, α)` is the chassis acceleration (CG linear
/// acceleration and angular acceleration, chassis axes).
#[derive(Clone, Copy, Debug)]
pub struct AssemblyDynamics {
    pub x0: Vector6<f64>,
    pub x1: Matrix6<f64>,
}

/// Inputs describing the chassis motion seen by an assembly.
#[derive(Clone, Copy, Debug)]
pub struct ChassisMotion {
    /// Chassis angular velocity (chassis axes).
    pub omega: Vector3<f64>,
    /// Assembly CG relative to the chassis (sprung) CG.
    pub r_cg: Vector3<f64>,
}

/// Newton–Euler balance of the assembly. `wrench` is the applied wrench (force, moment
/// about the assembly CG, chassis axes) excluding link forces and inertia. None when the
/// balance is singular (a linkage at its kinematic limit).
pub fn assembly_dynamics(
    def: &AssemblyDef,
    k: &Kinematics,
    ends: &ChassisEnds,
    motion: &ChassisMotion,
    wrench: &Vector6<f64>,
) -> Option<AssemblyDynamics> {
    let nl = def.n_links;
    // Bias of the relative acceleration constraint rows (velocity-product terms).
    let mut b = Vector6::zeros();
    for i in 0..nl {
        let u = k.u[i];
        if let Some(ln) = &def.links[i].line {
            // e = n·(p + q − c), n and q = R a fixed in the assembly: ë = J·(a, α) +
            // n·(ω×(ω×q)) − n·c̈ + 2 (ω×n)·(v + ω×q − ċ) + (ω×(ω×n))·(p + q − c).
            let w = k.w;
            let q = k.rot * ln.point;
            let d = k.pose.p + q - ends.pos[i];
            let dd = k.v + w.cross(&q) - ends.vel[i];
            b[i] = u.dot(&ends.acc[i]) - u.dot(&w.cross(&w.cross(&q))) - 2.0 * w.cross(&u).dot(&dd) - w.cross(&w.cross(&u)).dot(&d);
            continue;
        }
        let centripetal = k.w.cross(&k.w.cross(&k.r[i]));
        let dd = k.ddot[i];
        b[i] = u.dot(&ends.acc[i]) - u.dot(&centripetal) - (dd.norm_squared() - u.dot(&dd).powi(2)) / k.len[i];
    }
    for j in 0..def.n_coords {
        let centripetal = k.w.cross(&k.w.cross(&k.rw[j]));
        b[nl + j] = -centripetal.y;
    }
    let pb = k.jac_inv * b;
    // Mass matrix of the assembly (chassis axes).
    let mut m = Matrix6::zeros();
    m.fixed_view_mut::<3, 3>(0, 0).copy_from(&(Matrix3::identity() * def.mass));
    m.fixed_view_mut::<3, 3>(3, 3).copy_from(&def.inertia_at(k));
    // Absolute-acceleration bias from chassis rotation (centripetal, Coriolis).
    let om = motion.omega;
    let mut h = Vector6::zeros();
    let lin = om.cross(&om.cross(&motion.r_cg)) + 2.0 * om.cross(&k.v);
    let ang = om.cross(&k.w);
    h.fixed_rows_mut::<3>(0).copy_from(&lin);
    h.fixed_rows_mut::<3>(3).copy_from(&ang);
    // Matrix A = [J_Lᵀ | M P S].
    let mut a = Matrix6::zeros();
    for i in 0..nl {
        for c in 0..6 {
            a[(c, i)] = k.jac[(i, c)];
        }
    }
    for j in 0..def.n_coords {
        let col = m * k.jac_inv.column(nl + j);
        a.set_column(nl + j, &col);
    }
    // Chassis acceleration map T: assembly CG acceleration from (a_cg, α).
    let mut t = Matrix6::identity();
    let rx = motion.r_cg.cross_matrix();
    t.fixed_view_mut::<3, 3>(0, 3).copy_from(&(-rx));
    let lu = a.lu();
    let rhs0 = wrench - m * (h + pb);
    let x0 = lu.solve(&rhs0)?;
    let x1 = lu.solve(&(-(m * t)))?;
    Some(AssemblyDynamics { x0, x1 })
}

/// Static solve at rest: unknowns = link forces + one force per spring (compression
/// positive, acting along `spring_dirs` on the assembly at `spring_points`), given the
/// applied wrench (e.g. tyre load + gravity). Returns (λ, spring forces).
pub fn static_spring_forces(
    def: &AssemblyDef,
    k: &Kinematics,
    spring_points: &[Vector3<f64>],
    spring_dirs: &[Vector3<f64>],
    wrench: &Vector6<f64>,
) -> ([f64; MAX_LINKS], [f64; MAX_COORDS]) {
    let nl = def.n_links;
    assert_eq!(spring_points.len(), def.n_coords);
    let mut a = Matrix6::zeros();
    for i in 0..nl {
        for c in 0..6 {
            a[(c, i)] = -k.jac[(i, c)];
        }
    }
    for (j, (p, e)) in spring_points.iter().zip(spring_dirs).enumerate() {
        let m = p.cross(e);
        let col = Vector6::new(e.x, e.y, e.z, m.x, m.y, m.z);
        a.set_column(nl + j, &col);
    }
    let x = a.lu().solve(&(-wrench)).expect("static suspension solve singular");
    let mut lam = [0.0; MAX_LINKS];
    let mut f = [0.0; MAX_COORDS];
    for i in 0..nl {
        lam[i] = x[i];
    }
    for j in 0..def.n_coords {
        f[j] = x[nl + j];
    }
    (lam, f)
}

/// Build an assembly from design geometry: chassis ends `c` (with pickup indices, offsets
/// and rack flags), assembly ends `b` (absolute design positions), wheel centres, CG.
#[allow(clippy::too_many_arguments)]
pub fn build_assembly(
    pickups: &[(usize, Vector3<f64>, Vector3<f64>, bool)],
    body_points: &[Vector3<f64>],
    wheel_centres: &[Vector3<f64>],
    cg: Vector3<f64>,
    mass: f64,
    inertia: Matrix3<f64>,
) -> AssemblyDef {
    let n_links = pickups.len();
    let n_coords = wheel_centres.len();
    assert_eq!(n_links + n_coords, 6);
    let mut links = [LinkDef { pickup: 0, offset: Vector3::zeros(), rack: false, body: Vector3::zeros(), length: 0.0, line: None }; MAX_LINKS];
    for (i, (&(pickup, node_pos, offset, rack), b)) in pickups.iter().zip(body_points).enumerate() {
        let chassis_end = node_pos + offset;
        links[i] = LinkDef { pickup, offset, rack, body: b - cg, length: (b - chassis_end).norm(), line: None };
    }
    let mut wheel = [Vector3::zeros(); MAX_COORDS];
    let mut wheel_y0 = [0.0; MAX_COORDS];
    for (j, w) in wheel_centres.iter().enumerate() {
        wheel[j] = w - cg;
        wheel_y0[j] = w.y;
    }
    AssemblyDef { n_links, links, n_coords, wheel, wheel_y0, cg0: cg, mass, inertia }
}

impl AssemblyDef {
    /// Turn row `i` into a plane row: its chassis point held in the plane through the
    /// assembly point `point` (absolute design position) with unit normal `normal`. The
    /// chassis point must lie in that plane at design.
    pub fn set_plane_row(&mut self, i: usize, point: Vector3<f64>, normal: Vector3<f64>) {
        let l = &mut self.links[i];
        l.line = Some(LineRow { point: point - self.cg0, normal: normal.normalize() });
        l.body = point - self.cg0;
        l.length = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A front corner with the roadster's proportions (right side).
    fn front() -> (AssemblyDef, ChassisEnds) {
        let lf = Vector3::new(1.250, 0.130, 0.225);
        let lr = Vector3::new(0.975, 0.130, 0.245);
        let uf = Vector3::new(1.205, 0.370, 0.270);
        let ur = Vector3::new(0.985, 0.370, 0.280);
        let rk = Vector3::new(1.230, 0.175, 0.140);
        let lbj = Vector3::new(1.1125, 0.135, 0.590);
        let ubj = Vector3::new(1.090, 0.395, 0.560);
        let tro = Vector3::new(1.230, 0.180, 0.600);
        let wc = Vector3::new(1.1125, 0.262, 0.668);
        let tri_off = Vector3::new(0.0, 0.0, 0.10);
        let pickups = [
            (0, lf, Vector3::zeros(), false),
            (1, lr, Vector3::zeros(), false),
            (2, uf, Vector3::zeros(), false),
            (3, ur, Vector3::zeros(), false),
            (4, rk, tri_off, true),
        ];
        let body = [lbj, lbj, ubj, ubj, tro];
        let cg = wc - Vector3::new(0.0, 0.0, 0.03);
        let def = build_assembly(&pickups, &body, &[wc], cg, 22.0, Matrix3::from_diagonal(&Vector3::new(0.5, 0.4, 0.5)));
        let mut ends = ChassisEnds::default();
        for (i, p) in pickups.iter().enumerate() {
            ends.pos[i] = p.1 + p.2;
        }
        (def, ends)
    }

    /// de Dion: A-frame to the tube centre plus two radius arms.
    fn rear() -> (AssemblyDef, ChassisEnds) {
        let ab_r = Vector3::new(-0.750, 0.120, 0.150);
        let ab_l = Vector3::new(-0.750, 0.120, -0.150);
        let bm_r = Vector3::new(-0.750, 0.320, 0.500);
        let bm_l = Vector3::new(-0.750, 0.320, -0.500);
        let apex = Vector3::new(-1.150, 0.170, 0.0);
        let ra_r = Vector3::new(-1.1125, 0.330, 0.560);
        let ra_l = Vector3::new(-1.1125, 0.330, -0.560);
        let wr = Vector3::new(-1.1125, 0.262, 0.658);
        let wl = Vector3::new(-1.1125, 0.262, -0.658);
        let pickups = [
            (0, ab_r, Vector3::zeros(), false),
            (1, ab_l, Vector3::zeros(), false),
            (2, bm_r, Vector3::zeros(), false),
            (3, bm_l, Vector3::zeros(), false),
        ];
        let body = [apex, apex, ra_r, ra_l];
        let cg = Vector3::new(-1.13, 0.262, 0.0);
        let def = build_assembly(&pickups, &body, &[wl, wr], cg, 62.0, Matrix3::from_diagonal(&Vector3::new(20.0, 22.0, 3.0)));
        let mut ends = ChassisEnds::default();
        for (i, p) in pickups.iter().enumerate() {
            ends.pos[i] = p.1;
        }
        (def, ends)
    }

    /// A strut front corner (right side): lower arm (two links), tie rod, and the strut's
    /// top mount held on the strut axis by two plane rows.
    fn strut() -> (AssemblyDef, ChassisEnds) {
        let lf = Vector3::new(1.190, 0.200, 0.280);
        let lr = Vector3::new(0.930, 0.205, 0.300);
        let rk = Vector3::new(0.950, 0.345, 0.180);
        let top = Vector3::new(1.060, 0.640, 0.490);
        let lbj = Vector3::new(1.085, 0.135, 0.575);
        let tro = Vector3::new(0.950, 0.300, 0.560);
        let wc = Vector3::new(1.085, 0.266, 0.627);
        let low = Vector3::new(1.0767, 0.33, 0.548);
        let pickups = [
            (0, lf, Vector3::zeros(), false),
            (1, lr, Vector3::zeros(), false),
            (2, rk, Vector3::zeros(), true),
            (3, top, Vector3::zeros(), false),
            (3, top, Vector3::zeros(), false),
        ];
        let body = [lbj, lbj, tro, top, top];
        let cg = wc - Vector3::new(0.0, 0.0, 0.02);
        let mut def = build_assembly(&pickups, &body, &[wc], cg, 27.0, Matrix3::from_diagonal(&Vector3::new(0.8, 0.6, 0.7)));
        let axis = (top - low).normalize();
        let n1 = axis.cross(&Vector3::x()).normalize();
        let n2 = axis.cross(&n1);
        def.set_plane_row(3, top, n1);
        def.set_plane_row(4, top, n2);
        let mut ends = ChassisEnds::default();
        for (i, p) in pickups.iter().enumerate() {
            ends.pos[i] = p.1;
        }
        (def, ends)
    }

    /// A leaf-sprung rigid axle: two front-link equivalents, a wind-up link and a lateral
    /// plane row (both wheels, two coordinates).
    fn leaf() -> (AssemblyDef, ChassisEnds) {
        let eye_r = Vector3::new(-0.60, 0.36, 0.50);
        let eye_l = Vector3::new(-0.60, 0.36, -0.50);
        let seat_r = Vector3::new(-1.085, 0.33, 0.50);
        let seat_l = Vector3::new(-1.085, 0.33, -0.50);
        let piv_r = eye_r + (seat_r - eye_r) * 0.25;
        let piv_l = eye_l + (seat_l - eye_l) * 0.25;
        let wu_c = Vector3::new(-0.80, 0.21, 0.0);
        let wu_b = Vector3::new(-1.085, 0.21, 0.0);
        let lat = Vector3::new(-1.085, 0.36, 0.0);
        let wr = Vector3::new(-1.085, 0.266, 0.629);
        let wl = Vector3::new(-1.085, 0.266, -0.629);
        let pickups = [
            (0, eye_r, piv_r - eye_r, false),
            (1, eye_l, piv_l - eye_l, false),
            (2, wu_c, Vector3::zeros(), false),
            (3, lat, Vector3::zeros(), false),
        ];
        let body = [seat_r, seat_l, wu_b, lat];
        let cg = Vector3::new(-1.085, 0.268, -0.035);
        let mut def = build_assembly(&pickups, &body, &[wl, wr], cg, 68.0, Matrix3::from_diagonal(&Vector3::new(25.0, 26.0, 2.0)));
        def.set_plane_row(3, lat, Vector3::z());
        let mut ends = ChassisEnds::default();
        for (i, p) in pickups.iter().enumerate() {
            ends.pos[i] = p.1 + p.2;
        }
        (def, ends)
    }

    #[test]
    fn plane_rows_hold_the_point_on_its_line() {
        let (def, ends) = strut();
        let mut pose = def.design_pose();
        for s in [-0.06, -0.02, 0.03, 0.07] {
            let k = def.kinematics(&ends, &[s, 0.0], &[0.0; 2], &mut pose);
            assert!(k.ok);
            // The top mount's chassis point stays on the strut axis through the moving
            // body point: its offset from the body point is along the axis.
            for i in [3, 4] {
                let ln = def.links[i].line.unwrap();
                let q = k.pose.p + k.rot * ln.point;
                let n = k.rot * ln.normal;
                assert!(n.dot(&(q - ends.pos[i])).abs() < 1e-12);
            }
        }
        let (def, ends) = leaf();
        let mut pose = def.design_pose();
        let k = def.kinematics(&ends, &[0.04, -0.03], &[0.0; 2], &mut pose);
        let ln = def.links[3].line.unwrap();
        let q = k.pose.p + k.rot * ln.point;
        assert!((k.rot * ln.normal).dot(&(q - ends.pos[3])).abs() < 1e-12);
    }

    #[test]
    fn pose_solver_recovers_design_and_tracks_travel() {
        for (def, ends) in [front(), rear(), strut(), leaf()] {
            let mut pose = def.design_pose();
            let it = def.solve_pose(&ends, &[0.0; 2], &mut pose);
            assert_eq!(it, Some(0));
            let s = [0.03, -0.02];
            let k = def.kinematics(&ends, &s, &[0.0; 2], &mut pose);
            for j in 0..def.n_coords {
                let y = k.pose.p.y + k.rw[j].y;
                assert!((y - def.wheel_y0[j] - s[j]).abs() < 1e-12);
            }
            for i in 0..def.n_links {
                if def.links[i].line.is_none() {
                    assert!((k.len[i] - def.links[i].length).abs() < 1e-12);
                }
            }
        }
    }

    /// The velocity Jacobian must match finite differences of the position solver.
    #[test]
    fn kinematic_jacobian_matches_finite_differences() {
        for (def, ends) in [front(), rear(), strut(), leaf()] {
            let s0 = [0.01, -0.015];
            let mut pose = def.design_pose();
            let k = def.kinematics(&ends, &s0, &[0.0; 2], &mut pose);
            let tw = def.coordinate_twists(&k);
            for j in 0..def.n_coords {
                let h = 1e-6;
                let mut sp = s0;
                sp[j] += h;
                let mut sm = s0;
                sm[j] -= h;
                let mut pp = pose;
                let mut pm = pose;
                def.solve_pose(&ends, &sp, &mut pp).unwrap();
                def.solve_pose(&ends, &sm, &mut pm).unwrap();
                let dp = (pp.p - pm.p) / (2.0 * h);
                let dr = (pp.q * pm.q.inverse()).scaled_axis() / (2.0 * h);
                for c in 0..3 {
                    assert!((dp[c] - tw[j][c]).abs() < 1e-6, "dp {dp} vs {}", tw[j]);
                    assert!((dr[c] - tw[j][3 + c]).abs() < 1e-6, "dr {dr} vs {}", tw[j]);
                }
            }
        }
    }

    /// Virtual work: with the chassis at rest, links do no work, and the generalised
    /// accelerations satisfy twistᵀ (W − M a) = 0 for every coordinate.
    #[test]
    fn force_solve_is_consistent_with_kinematic_jacobian() {
        for (def, ends) in [front(), rear(), strut(), leaf()] {
            let s0 = [0.02, -0.01];
            let mut pose = def.design_pose();
            let k = def.kinematics(&ends, &s0, &[0.0; 2], &mut pose);
            let w = Vector6::new(120.0, 1500.0, -300.0, 40.0, -25.0, 60.0);
            let motion = ChassisMotion { omega: Vector3::zeros(), r_cg: Vector3::zeros() };
            let dynm = assembly_dynamics(&def, &k, &ends, &motion, &w).unwrap();
            let tw = def.coordinate_twists(&k);
            let mut m = Matrix6::zeros();
            m.fixed_view_mut::<3, 3>(0, 0).copy_from(&(Matrix3::identity() * def.mass));
            m.fixed_view_mut::<3, 3>(3, 3).copy_from(&def.inertia_at(&k));
            let mut acc = Vector6::zeros();
            for j in 0..def.n_coords {
                acc += tw[j] * dynm.x0[def.n_links + j];
            }
            // Newton–Euler residual including link forces is zero.
            let mut link_wrench = Vector6::zeros();
            for i in 0..def.n_links {
                let row = k.jac.row(i).transpose();
                link_wrench -= row * dynm.x0[i];
            }
            let res = w + link_wrench - m * acc;
            assert!(res.amax() < 1e-8, "residual {res}");
            // Generalised equations: twistᵀ(W − M acc) = 0 (links do no virtual work).
            for j in 0..def.n_coords {
                let q = tw[j].dot(&(w - m * acc));
                assert!(q.abs() < 1e-8, "generalised residual {q}");
                let lw = tw[j].dot(&link_wrench);
                assert!(lw.abs() < 1e-8, "links do work {lw}");
            }
        }
    }

    /// Chassis-acceleration response: if the applied wrench is exactly what the assembly
    /// needs to follow a rigidly accelerating chassis (no rotation rate), link forces and
    /// generalised accelerations vanish.
    #[test]
    fn chassis_acceleration_response_is_rigid_following() {
        for (def, ends) in [front(), rear(), strut(), leaf()] {
            let mut pose = def.design_pose();
            let k = def.kinematics(&ends, &[0.01, 0.0], &[0.0; 2], &mut pose);
            let r_cg = def.cg0 - Vector3::new(0.0, 0.40, 0.05);
            let motion = ChassisMotion { omega: Vector3::zeros(), r_cg };
            let ac = Vector6::new(3.0, -2.0, 5.0, 0.7, -1.1, 0.4);
            let alpha = Vector3::new(ac[3], ac[4], ac[5]);
            let lin = Vector3::new(ac[0], ac[1], ac[2]) + alpha.cross(&r_cg);
            let i = def.inertia_at(&k);
            let mom = i * alpha;
            let w = Vector6::new(def.mass * lin.x, def.mass * lin.y, def.mass * lin.z, mom.x, mom.y, mom.z);
            let d = assembly_dynamics(&def, &k, &ends, &motion, &w).unwrap();
            let x = d.x0 + d.x1 * ac;
            assert!(x.amax() < 1e-8, "x {x}");
        }
    }

    /// At static load the vertical components of link + spring forces balance the tyre
    /// load minus the assembly weight.
    #[test]
    fn static_balance_of_tyre_load() {
        let (def, ends) = front();
        let mut pose = def.design_pose();
        let k = def.kinematics(&ends, &[0.0; 2], &[0.0; 2], &mut pose);
        let fz = 1500.0;
        let contact = def.wheel[0] - Vector3::new(0.0, 0.262, 0.0);
        let g = -9.81 * def.mass;
        let f = Vector3::new(0.0, fz + g, 0.0);
        let m = contact.cross(&Vector3::new(0.0, fz, 0.0));
        let w = Vector6::new(f.x, f.y, f.z, m.x, m.y, m.z);
        let spring_top = Vector3::new(1.095, 0.500, 0.380);
        let lbj = Vector3::new(1.1125, 0.135, 0.590);
        let sp = lbj - def.cg0;
        let dir = (lbj - spring_top).normalize();
        let (lam, fs) = static_spring_forces(&def, &k, &[sp], &[dir], &w);
        let mut vertical = fz + g + fs[0] * dir.y;
        for i in 0..def.n_links {
            vertical -= lam[i] * k.u[i].y;
        }
        assert!(vertical.abs() < 1e-8, "vertical imbalance {vertical}");
        assert!(fs[0] > fz, "spring compressed more than tyre load (motion ratio < 1): {}", fs[0]);
    }
}
