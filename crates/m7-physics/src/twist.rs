//! Twist-beam rear axle: two trailing arms, each pivoting on its body bush, welded to a
//! cross beam that is stiff in bending and soft in torsion (an open section), ahead of
//! the wheel centres. See [`crate::axle::TwistBeam`] for the data.
//!
//! Kinematics (rigid arms and beam, the beam's torsion its only compliance). In heave both
//! arms turn together about the line through the two bushes: a pair of trailing arms. In
//! roll (one wheel up, the other down) the beam twists about its shear centre; the middle
//! of the beam does not move (symmetry), so each half (arm and half beam) turns about the
//! line from its bush to the shear centre at the car's centreline. Those two axes cross
//! at the bush, so each half only ever turns about its bush:
//!
//! ```text
//!   R_b = R(â_h, φ_h) · R(â_b, φ_r),   b = left, right
//! ```
//!
//! with `â_h` the bush-to-bush axis, `â_b` the bush-to-shear-centre axis of that side
//! (mirror images), `φ_h` the heave and `φ_r` the roll parameter. The heave rotation is
//! outermost, so a change of `φ_h` at any pose turns both halves rigidly about the bush
//! line (the property the force solve below relies on). The two wheels' heights give
//! `(φ_h, φ_r)` (a 2×2 Newton solve). The halves' relative rotation is
//! `φ_r R_h (â_r − â_l)`, about the beam's own (lateral) axis: the beam's twist
//! `ψ = c φ_r`, `c = |â_r − â_l|` (exact in this description, not a small-angle
//! approximation of it). Camber and toe in roll follow from the axes, i.e. from where the
//! beam (its shear centre) sits between the bushes and the wheel centres: at the bushes
//! the halves are plain trailing arms (the wheels lean with the body), at the wheel
//! centres the axle rolls like a rigid beam (the wheels stay upright to the road).
//!
//! Each half is an assembly of its own in the car, with one coordinate (its wheel's
//! travel) and three plane rows at its bush (normals x, y, z of the half: the bush's
//! force); but its pose depends on both wheels' travels, so the pair is solved together:
//!
//! * accelerations: the generalised (virtual work) equations of the two-coordinate
//!   system: `Σ_b T_bjᵀ (W_b − M_b a_b) = 0`, `T_bj` the twist of half `b` per unit travel
//!   of wheel `j`. The forces between the halves (the beam's bending and shear) do no work
//!   on compatible motion and drop out; the beam's torsion is an applied pair of equal
//!   and opposite torques about the beam axis (`torsion_wrenches`), which does work
//!   `−K ψ dψ` exactly;
//! * bush forces: the whole axle's Newton–Euler balance, `Σ_b (M_b a_b − W_b)`, carried
//!   by the two bushes. Two point forces cannot make a moment about the line through
//!   them, but that component is the heave equation, already zero; and the share of the
//!   force along the bush line between the two bushes is statically indeterminate with
//!   rigid bushes: it is split equally (equal bushes on a beam rigid in lateral bending).
//!
//! Compliance steer: the bushes' fore-aft compliance lets the whole axle yaw about the
//! middle of the bush line under the tyres' moment about it (side forces acting behind
//! the bushes, a difference of the two longitudinal forces, the aligning moments). It is
//! quasi-static (the yaw's inertia neglected): the car turns the axle's wheels about the
//! chassis' vertical by `M / k_yaw` before the tyres' slip is formed (a two-pass
//! evaluation of the axle's tyres, see `Model::eval`); the wheels' small displacement from
//! the yaw is not applied. Not modelled: the bushes' radial compliance laterally and
//! vertically, and the arms' and beam's bending compliance. With the flexing frame the bushes
//! translate with their frame nodes; the axes keep their design directions (the frame's
//! local rotation at the bushes is not passed to the axle).

use crate::suspension::{AssemblyDef, AssemblyDynamics, ChassisEnds, Kinematics, Pose, MAX_COORDS, MAX_LINKS};
use nalgebra::{Matrix2, Matrix3, Matrix6, UnitQuaternion, Vector2, Vector3, Vector6};

/// The axle as the car uses it: design geometry, axes and the beam's torsion rate.
#[derive(Clone, Copy, Debug)]
pub struct TwistPair {
    /// Assembly indices of the left and right halves.
    pub asm: [usize; 2],
    /// Design bush centres (left, right), chassis frame.
    pub bush0: [Vector3<f64>; 2],
    /// Unit heave axis (left bush to right bush).
    pub axis_h: Vector3<f64>,
    /// Unit roll axes, bush to shear centre (left, right).
    pub axis_r: [Vector3<f64>; 2],
    /// |â_r − â_l|: beam twist per unit roll parameter.
    pub c: f64,
    /// Beam torsion rate [Nm/rad] (with anything twisting with it, e.g. a bar inside it).
    pub k_t: f64,
    /// Yaw rate of the whole axle on its bushes about the middle of the bush line
    /// [Nm/rad], 2 k_x (half the bush spacing)²; zero: rigid bushes (no compliance steer).
    pub k_yaw: f64,
}

/// Motion of the pair at one state: the parameters, their rates, each half's twist per
/// unit travel of each wheel and the relative acceleration at zero wheel accelerations.
#[derive(Clone, Copy, Debug)]
pub struct PairMotion {
    pub phi: [f64; 2],
    pub phid: [f64; 2],
    /// `tw[b][j]`: (v of the CG, ω) of half b per unit travel rate of wheel j.
    pub tw: [[Vector6<f64>; 2]; 2],
    /// Relative acceleration of each half's CG and its angular acceleration with both
    /// wheels' travel accelerations zero (chassis frame, velocity products).
    pub bias: [Vector6<f64>; 2],
}

fn rot(axis: &Vector3<f64>, ang: f64) -> UnitQuaternion<f64> {
    UnitQuaternion::from_scaled_axis(axis * ang)
}

impl TwistPair {
    /// Orientation of half `b` at the parameters.
    pub fn orientation(&self, b: usize, phi: [f64; 2]) -> UnitQuaternion<f64> {
        rot(&self.axis_h, phi[0]) * rot(&self.axis_r[b], phi[1])
    }

    /// Roll axis of half `b` at the parameters (turned by the heave rotation).
    fn roll_axis(&self, phi: [f64; 2], b: usize) -> Vector3<f64> {
        rot(&self.axis_h, phi[0]) * self.axis_r[b]
    }

    /// Beam twist [rad] at the parameters.
    pub fn twist(&self, phi: [f64; 2]) -> f64 {
        self.c * phi[1]
    }

    /// Energy stored in the beam's torsion [J].
    pub fn energy(&self, phi: [f64; 2]) -> f64 {
        let psi = self.twist(phi);
        0.5 * self.k_t * psi * psi
    }

    /// Wheel heights (chassis Y) and their Jacobian against (φ_h, φ_r), for current bush
    /// positions `bush`.
    fn heights(&self, defs: [&AssemblyDef; 2], bush: [Vector3<f64>; 2], phi: [f64; 2]) -> (Vector2<f64>, Matrix2<f64>) {
        let mut y = Vector2::zeros();
        let mut g = Matrix2::zeros();
        for b in 0..2 {
            let q = self.orientation(b, phi);
            let d0 = defs[b].cg0 + defs[b].wheel[0] - self.bush0[b];
            let d = q * d0;
            y[b] = bush[b].y + d.y;
            g[(b, 0)] = self.axis_h.cross(&d).y;
            g[(b, 1)] = self.roll_axis(phi, b).cross(&d).y;
        }
        (y, g)
    }

    /// Solve the parameters for wheel travels `s` (left, right), warm-started from `phi`.
    /// None where the solve fails (no regular pose).
    pub fn solve(&self, defs: [&AssemblyDef; 2], bush: [Vector3<f64>; 2], s: [f64; 2], phi: &mut [f64; 2]) -> Option<usize> {
        let target = Vector2::new(defs[0].wheel_y0[0] + s[0], defs[1].wheel_y0[0] + s[1]);
        for it in 0..30 {
            let (y, g) = self.heights(defs, bush, *phi);
            let r = y - target;
            if !r.iter().all(|v| v.is_finite()) {
                return None;
            }
            if r.amax() < 1e-13 {
                return Some(it);
            }
            let d = g.try_inverse()? * r;
            phi[0] -= d[0];
            phi[1] -= d[1];
        }
        let (y, _) = self.heights(defs, bush, *phi);
        ((y - target).amax() < 1e-9).then_some(30)
    }

    /// Rates, twists and bias of the pair at solved parameters `phi`, wheel travel rates
    /// `sd` and bush velocities `vbush` (the frame's flex).
    pub fn motion(&self, defs: [&AssemblyDef; 2], bush: [Vector3<f64>; 2], vbush: [Vector3<f64>; 2], phi: [f64; 2], sd: [f64; 2]) -> Option<PairMotion> {
        let (_, g) = self.heights(defs, bush, phi);
        let gi = g.try_inverse()?;
        let phid_v = gi * Vector2::new(sd[0] - vbush[0].y, sd[1] - vbush[1].y);
        let phid = [phid_v[0], phid_v[1]];
        let ah = self.axis_h;
        let mut d = [Vector3::zeros(); 2];
        let mut r = [Vector3::zeros(); 2];
        let mut e = [Vector3::zeros(); 2];
        let mut w = [Vector3::zeros(); 2];
        let mut a0 = [Vector3::zeros(); 2];
        let mut q = Vector2::zeros();
        for b in 0..2 {
            let o = self.orientation(b, phi);
            d[b] = o * (defs[b].cg0 + defs[b].wheel[0] - self.bush0[b]);
            r[b] = o * (defs[b].cg0 - self.bush0[b]);
            e[b] = self.roll_axis(phi, b);
            w[b] = ah * phid[0] + e[b] * phid[1];
            // d(R_h â_b)/dt = φ̇_h â_h × R_h â_b.
            a0[b] = ah.cross(&e[b]) * (phid[0] * phid[1]);
            q[b] = (a0[b].cross(&d[b]) + w[b].cross(&w[b].cross(&d[b]))).y;
        }
        // Parameter accelerations with zero wheel accelerations.
        let pdd = -(gi * q);
        let mut tw = [[Vector6::zeros(); 2]; 2];
        let mut bias = [Vector6::zeros(); 2];
        for b in 0..2 {
            for j in 0..2 {
                let om = ah * gi[(0, j)] + e[b] * gi[(1, j)];
                let v = om.cross(&r[b]);
                tw[b][j] = Vector6::new(v.x, v.y, v.z, om.x, om.y, om.z);
            }
            let al = ah * pdd[0] + e[b] * pdd[1] + a0[b];
            let lin = al.cross(&r[b]) + w[b].cross(&w[b].cross(&r[b]));
            bias[b] = Vector6::new(lin.x, lin.y, lin.z, al.x, al.y, al.z);
        }
        Some(PairMotion { phi, phid, tw, bias })
    }

    /// Both halves' kinematics for the car (rows: the three bush plane rows). `phi` is the
    /// warm start and is updated. None where there is no pose.
    pub fn kinematics(
        &self,
        defs: [&AssemblyDef; 2],
        ends: [&ChassisEnds; 2],
        s: [f64; 2],
        sd: [f64; 2],
        phi: &mut [f64; 2],
    ) -> ([Kinematics; 2], Option<PairMotion>) {
        let bush = [ends[0].pos[0], ends[1].pos[0]];
        let vbush = [ends[0].vel[0], ends[1].vel[0]];
        let it = self.solve(defs, bush, s, phi);
        let m = it.and_then(|_| self.motion(defs, bush, vbush, *phi, sd));
        let mut out = [Kinematics::empty(), Kinematics::empty()];
        let Some(m) = m else { return (out, None) };
        for b in 0..2 {
            let def = defs[b];
            let q = self.orientation(b, m.phi);
            let rotm = q.to_rotation_matrix().into_inner();
            let p = bush[b] + q * (def.cg0 - self.bush0[b]);
            let rb = p - bush[b];
            let w = self.axis_h * m.phid[0] + self.roll_axis(m.phi, b) * m.phid[1];
            let v = vbush[b] + w.cross(&rb);
            let mut k = Kinematics::empty();
            k.pose = Pose { p, q };
            k.rot = rotm;
            k.v = v;
            k.w = w;
            for l in 0..def.n_links {
                let ln = def.links[l].line.expect("twist-beam rows are plane rows");
                k.r[l] = ends[b].pos[l] - p;
                k.u[l] = rotm * ln.normal;
                k.len[l] = 1.0;
                k.ddot[l] = v + w.cross(&k.r[l]) - ends[b].vel[l];
            }
            k.rw[0] = rotm * def.wheel[0];
            // The coordinate twist (the other wheel held) in the generic slot.
            let own = m.tw[b][b];
            k.jac_inv.set_column(def.n_links, &own);
            k.iterations = it.unwrap_or(0);
            k.ok = true;
            out[b] = k;
        }
        (out, Some(m))
    }

    /// The beam's torsion as applied wrenches (force, moment about the CG) on the halves:
    /// equal and opposite torques about the beam's axis.
    pub fn torsion_wrenches(&self, phi: [f64; 2]) -> [Vector6<f64>; 2] {
        let n = rot(&self.axis_h, phi[0]) * (self.axis_r[1] - self.axis_r[0]) / self.c;
        let t = n * (-self.k_t * self.twist(phi));
        [Vector6::new(0.0, 0.0, 0.0, -t.x, -t.y, -t.z), Vector6::new(0.0, 0.0, 0.0, t.x, t.y, t.z)]
    }

    /// Dynamics of the pair, in the generic per-assembly form (`x = x0 + x1 a_c`, rows:
    /// the three bush rows' forces, then the half's own wheel's travel acceleration).
    /// `kins` and `m` from `kinematics`; `wrench` the applied wrenches (about each half's
    /// CG, without the bush forces); `om` the chassis angular velocity; `sprung_cg` the
    /// sprung CG (chassis frame).
    #[allow(clippy::too_many_arguments)]
    pub fn dynamics(
        &self,
        defs: [&AssemblyDef; 2],
        kins: [&Kinematics; 2],
        m: &PairMotion,
        wrench: [Vector6<f64>; 2],
        om: Vector3<f64>,
        sprung_cg: Vector3<f64>,
    ) -> Option<[AssemblyDynamics; 2]> {
        let mut mm = [Matrix6::zeros(); 2];
        let mut tc = [Matrix6::identity(); 2];
        let mut rhs_bias = [Vector6::zeros(); 2];
        for b in 0..2 {
            let k = kins[b];
            let def = defs[b];
            mm[b].fixed_view_mut::<3, 3>(0, 0).copy_from(&(Matrix3::identity() * def.mass));
            mm[b].fixed_view_mut::<3, 3>(3, 3).copy_from(&def.inertia_at(k));
            rhs_bias[b] = m.bias[b];
        }
        // Absolute-acceleration bias from the chassis rotation and the chassis
        // acceleration map, as in the generic solve.
        let r_cg = [kins[0].pose.p - sprung_cg, kins[1].pose.p - sprung_cg];
        let mut h = [Vector6::zeros(); 2];
        for b in 0..2 {
            let k = kins[b];
            h[b] = Vector6::zeros();
            h[b].fixed_rows_mut::<3>(0).copy_from(&(om.cross(&om.cross(&r_cg[b])) + 2.0 * om.cross(&k.v)));
            h[b].fixed_rows_mut::<3>(3).copy_from(&om.cross(&k.w));
            tc[b].fixed_view_mut::<3, 3>(0, 3).copy_from(&(-r_cg[b].cross_matrix()));
        }
        // Generalised mass matrix and right-hand sides.
        let mut a = Matrix2::zeros();
        let mut g0 = Vector2::zeros();
        let mut g1 = nalgebra::Matrix2x6::zeros();
        for b in 0..2 {
            let w0 = wrench[b] - mm[b] * (rhs_bias[b] + h[b]);
            let w1 = -(mm[b] * tc[b]);
            for j in 0..2 {
                let t = m.tw[b][j];
                for k in 0..2 {
                    a[(j, k)] += t.dot(&(mm[b] * m.tw[b][k]));
                }
                g0[j] += t.dot(&w0);
                let row = t.transpose() * w1;
                for c in 0..6 {
                    g1[(j, c)] += row[c];
                }
            }
        }
        let ai = a.try_inverse()?;
        let s0 = ai * g0;
        let s1 = ai * g1;
        // Required constraint wrench on each half, M a − W, as constant + per chassis
        // acceleration component; summed about the left bush.
        let o = kins[0].pose.p + kins[0].r[0];
        let o_r = kins[1].pose.p + kins[1].r[0];
        let mut res = [Vector6::zeros(); 7];
        for b in 0..2 {
            let cb = kins[b].pose.p;
            // Column 0: constant; 1..=6: per chassis acceleration component.
            for col in 0..7 {
                let mut acc = if col == 0 { rhs_bias[b] + h[b] } else { tc[b].column(col - 1).into_owned() };
                for j in 0..2 {
                    let sj = if col == 0 { s0[j] } else { s1[(j, col - 1)] };
                    acc += m.tw[b][j] * sj;
                }
                let mut f = mm[b] * acc;
                if col == 0 {
                    f -= wrench[b];
                }
                let fl = Vector3::new(f[0], f[1], f[2]);
                let ml = Vector3::new(f[3], f[4], f[5]) + (cb - o).cross(&fl);
                res[col] += Vector6::new(fl.x, fl.y, fl.z, ml.x, ml.y, ml.z);
            }
        }
        // Bush forces on the axle: F_r ⊥ the bush line from the moment about the left
        // bush, the force along the line split equally.
        let dv = o_r - o;
        let d2 = dv.norm_squared();
        let ah = dv / d2.sqrt();
        let split = |r: &Vector6<f64>| -> (Vector3<f64>, Vector3<f64>) {
            let f = Vector3::new(r[0], r[1], r[2]);
            let mo = Vector3::new(r[3], r[4], r[5]);
            let fr = mo.cross(&dv) / d2 + ah * (0.5 * f.dot(&ah));
            (f - fr, fr)
        };
        let mut out = [AssemblyDynamics { x0: Vector6::zeros(), x1: Matrix6::zeros() }; 2];
        for (col, r) in res.iter().enumerate() {
            let fs = split(r);
            for b in 0..2 {
                let fb = if b == 0 { fs.0 } else { fs.1 };
                let n_l = defs[b].n_links;
                for l in 0..n_l {
                    let lam = -fb.dot(&kins[b].u[l]);
                    if col == 0 {
                        out[b].x0[l] = lam;
                    } else {
                        out[b].x1[(l, col - 1)] = lam;
                    }
                }
                let sv = if col == 0 { s0[b] } else { s1[(b, col - 1)] };
                if col == 0 {
                    out[b].x0[n_l] = sv;
                } else {
                    out[b].x1[(n_l, col - 1)] = sv;
                }
            }
        }
        Some(out)
    }
}

const _: () = assert!(MAX_LINKS >= 3 && MAX_COORDS >= 1);
