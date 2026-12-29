//! Chassis dynamics helpers: mean-axis floating frame (6-DOF rigid body about the sprung
//! CG plus retained elastic modes), deformed pickup positions, modal force projection and
//! distribution of reaction wrenches over frame node sets.
//!
//! Modal equations: `q̈_i + 2 ζ ω_i q̇_i + ω_i² q_i = φ_iᵀ f`, with `f` the nodal forces in
//! the chassis frame (link reactions, coil-over/ARB mounts, engine and diff reactions) and
//! gravity `φᵀ M g` (zero to round-off for mean-axis modes, kept as specified). Inertial
//! coupling between elastic and rigid motion is neglected.

use crate::frame::FrameModel;
use nalgebra::{Matrix3, Quaternion, Vector3};

/// Maximum retained elastic modes (fixed state size).
pub const MAX_FLEX: usize = 12;
/// Maximum number of frame nodes that receive forces.
pub const MAX_PICKUPS: usize = 64;

/// Frame nodes that receive forces, with their mode shapes (translations).
#[derive(Clone, Debug)]
pub struct FlexTable {
    pub n_modes: usize,
    pub n: usize,
    pub node: [usize; MAX_PICKUPS],
    pub r0: [Vector3<f64>; MAX_PICKUPS],
    /// phi[mode][pickup]
    pub phi: [[Vector3<f64>; MAX_PICKUPS]; MAX_FLEX],
    pub omega: [f64; MAX_FLEX],
    pub gravity: [Vector3<f64>; MAX_FLEX],
}

impl FlexTable {
    pub fn new(frame: &FrameModel) -> FlexTable {
        let n_modes = frame.n_flex().min(MAX_FLEX);
        let mut omega = [0.0; MAX_FLEX];
        let mut gravity = [Vector3::zeros(); MAX_FLEX];
        for i in 0..n_modes {
            omega[i] = frame.omega[i];
            gravity[i] = frame.gravity_participation[i];
        }
        FlexTable {
            n_modes,
            n: 0,
            node: [0; MAX_PICKUPS],
            r0: [Vector3::zeros(); MAX_PICKUPS],
            phi: [[Vector3::zeros(); MAX_PICKUPS]; MAX_FLEX],
            omega,
            gravity,
        }
    }

    /// Register a frame node as a force pickup; returns its pickup index.
    pub fn add(&mut self, frame: &FrameModel, node: usize) -> usize {
        if let Some(i) = self.node[..self.n].iter().position(|&n| n == node) {
            return i;
        }
        assert!(self.n < MAX_PICKUPS, "too many pickups");
        let i = self.n;
        self.node[i] = node;
        self.r0[i] = frame.nodes[node].coords;
        for m in 0..self.n_modes {
            self.phi[m][i] = frame.phi_t[m][node];
        }
        self.n += 1;
        i
    }

    /// A pickup at the weighted mean of some frame nodes (weights summing to 1), moving
    /// with them (its mode shapes blended the same way): a force there reaches the nodes
    /// in those proportions. Never shared with another pickup.
    pub fn add_blend(&mut self, frame: &FrameModel, nodes: &[(usize, f64)]) -> usize {
        assert!(self.n < MAX_PICKUPS, "too many pickups");
        let i = self.n;
        self.node[i] = usize::MAX;
        self.r0[i] = nodes.iter().map(|&(n, w)| frame.nodes[n].coords * w).sum();
        for m in 0..self.n_modes {
            self.phi[m][i] = nodes.iter().map(|&(n, w)| frame.phi_t[m][n] * w).sum();
        }
        self.n += 1;
        i
    }

    /// Deformed positions and velocities of all pickups.
    pub fn deform(&self, q: &[f64], qd: &[f64], pos: &mut [Vector3<f64>; MAX_PICKUPS], vel: &mut [Vector3<f64>; MAX_PICKUPS]) {
        for p in 0..self.n {
            let mut r = self.r0[p];
            let mut v = Vector3::zeros();
            for m in 0..self.n_modes {
                r += self.phi[m][p] * q[m];
                v += self.phi[m][p] * qd[m];
            }
            pos[p] = r;
            vel[p] = v;
        }
    }

    /// Modal forces φᵀ f from pickup forces, plus gravity participation.
    pub fn modal_forces(&self, f: &[Vector3<f64>; MAX_PICKUPS], g_chassis: &Vector3<f64>, out: &mut [f64; MAX_FLEX]) {
        for m in 0..self.n_modes {
            let mut s = self.gravity[m].dot(g_chassis);
            for p in 0..self.n {
                s += self.phi[m][p].dot(&f[p]);
            }
            out[m] = s;
        }
    }
}

/// Least-norm distribution of a wrench over a set of pickups: f_k = F/n + ω × d_k with
/// J ω = M_centroid, J = Σ(|d|² I − d dᵀ). Exact in force and moment.
#[derive(Clone, Copy, Debug)]
pub struct NodeSet {
    pub n: usize,
    pub pickup: [usize; 8],
    pub d: [Vector3<f64>; 8],
    pub centroid: Vector3<f64>,
    pub j_inv: Matrix3<f64>,
}

impl NodeSet {
    pub fn new(table: &FlexTable, pickups: &[usize]) -> NodeSet {
        let n = pickups.len();
        assert!((3..=8).contains(&n));
        let mut c = Vector3::zeros();
        for &p in pickups {
            c += table.r0[p];
        }
        c /= n as f64;
        let mut set = NodeSet { n, pickup: [0; 8], d: [Vector3::zeros(); 8], centroid: c, j_inv: Matrix3::zeros() };
        let mut j = Matrix3::zeros();
        for (k, &p) in pickups.iter().enumerate() {
            let d = table.r0[p] - c;
            set.pickup[k] = p;
            set.d[k] = d;
            j += Matrix3::identity() * d.norm_squared() - d * d.transpose();
        }
        set.j_inv = j.try_inverse().expect("node set must not be collinear");
        set
    }

    /// Add the distribution of (force, moment about `about`) to pickup force accumulators.
    pub fn distribute(&self, force: &Vector3<f64>, moment: &Vector3<f64>, about: &Vector3<f64>, acc: &mut [Vector3<f64>; MAX_PICKUPS]) {
        let mc = moment - (self.centroid - about).cross(force);
        let w = self.j_inv * mc;
        let fa = force / self.n as f64;
        for k in 0..self.n {
            acc[self.pickup[k]] += fa + w.cross(&self.d[k]);
        }
    }
}

/// Quaternion derivative q̇ = ½ q ⊗ (0, ω_body).
pub fn quat_derivative(q: &Quaternion<f64>, w_body: &Vector3<f64>) -> Quaternion<f64> {
    let wq = Quaternion::new(0.0, w_body.x, w_body.y, w_body.z);
    (q * wq) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::FrameModel;

    /// The roadster, from her file.
    fn roadster() -> crate::CarParams {
        crate::CarFile::of_the_repository("scheggia").params()
    }

    #[test]
    fn node_set_distribution_is_exact() {
        let fm = FrameModel::new(roadster().body.frame, &roadster().frame_params, 4, 150.0);
        let mut t = FlexTable::new(&fm);
        let ids: Vec<usize> = ["EM_r", "EM_l", "TT_r", "TT_l"].iter().map(|n| t.add(&fm, fm.def.index(n))).collect();
        let set = NodeSet::new(&t, &ids);
        let f = Vector3::new(10.0, -40.0, 7.0);
        let m = Vector3::new(150.0, 20.0, -35.0);
        let about = Vector3::new(0.1, 0.4, 0.0);
        let mut acc = [Vector3::zeros(); MAX_PICKUPS];
        set.distribute(&f, &m, &about, &mut acc);
        let mut tf = Vector3::zeros();
        let mut tm = Vector3::zeros();
        for &p in &ids {
            tf += acc[p];
            tm += (t.r0[p] - about).cross(&acc[p]);
        }
        assert!((tf - f).norm() < 1e-9);
        assert!((tm - m).norm() < 1e-9);
    }
}
