//! 3D Euler–Bernoulli beam finite elements (2 nodes x 6 DOF), global assembly,
//! generalised eigen-solution and constrained static solution.
//!
//! DOF order per node: ux, uy, uz, θx, θy, θz. Element-local x runs from node a to node b.

use serde::{Deserialize, Serialize};
use nalgebra::{DMatrix, DVector, Matrix3, SMatrix, Vector3};

pub type Mat12 = SMatrix<f64, 12, 12>;

/// Isotropic material.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// Young's modulus [Pa].
    pub e: f64,
    /// Shear modulus [Pa].
    pub g: f64,
    /// Density [kg/m³].
    pub rho: f64,
}

impl Material {
    pub const STEEL: Material = Material { e: 205e9, g: 79e9, rho: 7850.0 };
    pub const ALUMINIUM: Material = Material { e: 70e9, g: 26e9, rho: 2700.0 };
}

/// Cross-section properties of a beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// Area [m²].
    pub area: f64,
    /// Second moment about local y [m⁴].
    pub iy: f64,
    /// Second moment about local z [m⁴].
    pub iz: f64,
    /// Torsion constant [m⁴].
    pub j: f64,
}

impl Section {
    /// Square hollow section, outside width `b`, wall `t`.
    pub fn square(b: f64, t: f64) -> Section {
        let bi = b - 2.0 * t;
        let area = b * b - bi * bi;
        let i = (b.powi(4) - bi.powi(4)) / 12.0;
        // Bredt–Batho thin-walled closed section: J = 4 A_m² t / s = t (b - t)³.
        let j = t * (b - t).powi(3);
        Section { area, iy: i, iz: i, j }
    }

    /// Round tube, outside diameter `d`, wall `t`.
    pub fn round(d: f64, t: f64) -> Section {
        let di = d - 2.0 * t;
        let area = std::f64::consts::PI / 4.0 * (d * d - di * di);
        let i = std::f64::consts::PI / 64.0 * (d.powi(4) - di.powi(4));
        Section { area, iy: i, iz: i, j: 2.0 * i }
    }

    /// Solid round rod of the given area (used for equivalent panel braces).
    pub fn rod_with_area(area: f64) -> Section {
        let i = area * area / (4.0 * std::f64::consts::PI);
        Section { area, iy: i, iz: i, j: 2.0 * i }
    }
}

/// Local 12x12 stiffness matrix.
pub fn beam_local_stiffness(s: &Section, m: &Material, l: f64) -> Mat12 {
    let mut k = Mat12::zeros();
    let ea = m.e * s.area / l;
    let gj = m.g * s.j / l;
    k[(0, 0)] = ea;
    k[(0, 6)] = -ea;
    k[(6, 0)] = -ea;
    k[(6, 6)] = ea;
    k[(3, 3)] = gj;
    k[(3, 9)] = -gj;
    k[(9, 3)] = -gj;
    k[(9, 9)] = gj;
    // Bending in local x–y plane (about z): DOFs uy1, θz1, uy2, θz2.
    let ez = m.e * s.iz / (l * l * l);
    let bz = [
        [12.0, 6.0 * l, -12.0, 6.0 * l],
        [6.0 * l, 4.0 * l * l, -6.0 * l, 2.0 * l * l],
        [-12.0, -6.0 * l, 12.0, -6.0 * l],
        [6.0 * l, 2.0 * l * l, -6.0 * l, 4.0 * l * l],
    ];
    let iz_dofs = [1, 5, 7, 11];
    // Bending in local x–z plane (about y): DOFs uz1, θy1, uz2, θy2.
    let ey = m.e * s.iy / (l * l * l);
    let by = [
        [12.0, -6.0 * l, -12.0, -6.0 * l],
        [-6.0 * l, 4.0 * l * l, 6.0 * l, 2.0 * l * l],
        [-12.0, 6.0 * l, 12.0, 6.0 * l],
        [-6.0 * l, 2.0 * l * l, 6.0 * l, 4.0 * l * l],
    ];
    let iy_dofs = [2, 4, 8, 10];
    for r in 0..4 {
        for c in 0..4 {
            k[(iz_dofs[r], iz_dofs[c])] += ez * bz[r][c];
            k[(iy_dofs[r], iy_dofs[c])] += ey * by[r][c];
        }
    }
    k
}

/// Local 12x12 consistent mass matrix (translational + torsional polar inertia).
pub fn beam_local_mass(s: &Section, m: &Material, l: f64) -> Mat12 {
    let mut mm = Mat12::zeros();
    let mt = m.rho * s.area * l;
    if mt == 0.0 {
        return mm;
    }
    let ax = mt / 6.0;
    mm[(0, 0)] = 2.0 * ax;
    mm[(0, 6)] = ax;
    mm[(6, 0)] = ax;
    mm[(6, 6)] = 2.0 * ax;
    let jp = m.rho * (s.iy + s.iz) * l / 6.0;
    mm[(3, 3)] = 2.0 * jp;
    mm[(3, 9)] = jp;
    mm[(9, 3)] = jp;
    mm[(9, 9)] = 2.0 * jp;
    let c = mt / 420.0;
    let bz = [
        [156.0, 22.0 * l, 54.0, -13.0 * l],
        [22.0 * l, 4.0 * l * l, 13.0 * l, -3.0 * l * l],
        [54.0, 13.0 * l, 156.0, -22.0 * l],
        [-13.0 * l, -3.0 * l * l, -22.0 * l, 4.0 * l * l],
    ];
    let by = [
        [156.0, -22.0 * l, 54.0, 13.0 * l],
        [-22.0 * l, 4.0 * l * l, -13.0 * l, -3.0 * l * l],
        [54.0, -13.0 * l, 156.0, 22.0 * l],
        [13.0 * l, -3.0 * l * l, 22.0 * l, 4.0 * l * l],
    ];
    let iz_dofs = [1, 5, 7, 11];
    let iy_dofs = [2, 4, 8, 10];
    for r in 0..4 {
        for cc in 0..4 {
            mm[(iz_dofs[r], iz_dofs[cc])] += c * bz[r][cc];
            mm[(iy_dofs[r], iy_dofs[cc])] += c * by[r][cc];
        }
    }
    mm
}

/// Rotation whose rows are the element-local axes expressed in global coordinates.
pub fn beam_rotation(a: &Vector3<f64>, b: &Vector3<f64>) -> Matrix3<f64> {
    let ex = (b - a).normalize();
    // Reference vector for local y: global Y unless the beam is (nearly) vertical.
    let reference = if ex.y.abs() < 0.9 { Vector3::y() } else { Vector3::x() };
    let ez = ex.cross(&reference).normalize();
    let ey = ez.cross(&ex);
    Matrix3::from_rows(&[ex.transpose(), ey.transpose(), ez.transpose()])
}

/// Global 12x12 stiffness and mass of one element.
pub fn beam_global(a: &Vector3<f64>, b: &Vector3<f64>, s: &Section, m: &Material) -> (Mat12, Mat12) {
    let l = (b - a).norm();
    let lam = beam_rotation(a, b);
    let mut t = Mat12::zeros();
    for blk in 0..4 {
        t.fixed_view_mut::<3, 3>(3 * blk, 3 * blk).copy_from(&lam);
    }
    let kl = beam_local_stiffness(s, m, l);
    let ml = beam_local_mass(s, m, l);
    (t.transpose() * kl * t, t.transpose() * ml * t)
}

/// One beam element for assembly.
#[derive(Clone, Copy, Debug)]
pub struct Element {
    pub a: usize,
    pub b: usize,
    pub section: Section,
    pub material: Material,
}

/// Assemble the global stiffness and mass matrices (6 DOF per node).
/// `lumped` adds translational point masses at nodes.
pub fn assemble(
    nodes: &[Vector3<f64>],
    elements: &[Element],
    lumped: &[(usize, f64)],
) -> (DMatrix<f64>, DMatrix<f64>) {
    let n = nodes.len() * 6;
    let mut k = DMatrix::zeros(n, n);
    let mut m = DMatrix::zeros(n, n);
    for e in elements {
        let (ke, me) = beam_global(&nodes[e.a], &nodes[e.b], &e.section, &e.material);
        let map = |i: usize| if i < 6 { 6 * e.a + i } else { 6 * e.b + i - 6 };
        for r in 0..12 {
            for c in 0..12 {
                k[(map(r), map(c))] += ke[(r, c)];
                m[(map(r), map(c))] += me[(r, c)];
            }
        }
    }
    for &(node, mass) in lumped {
        for d in 0..3 {
            m[(6 * node + d, 6 * node + d)] += mass;
        }
    }
    (k, m)
}

/// Solve K φ = ω² M φ for symmetric K and SPD M. Returns eigenvalues (ω²) ascending and
/// mass-normalised eigenvectors as columns.
pub fn generalized_eigen(k: &DMatrix<f64>, m: &DMatrix<f64>) -> (DVector<f64>, DMatrix<f64>) {
    let n = k.nrows();
    let chol = m.clone().cholesky().expect("mass matrix must be positive definite");
    let l = chol.l();
    let x = l.solve_lower_triangular(k).expect("triangular solve");
    let mut a = l.solve_lower_triangular(&x.transpose()).expect("triangular solve");
    // Symmetrise against round-off.
    for r in 0..n {
        for c in (r + 1)..n {
            let v = 0.5 * (a[(r, c)] + a[(c, r)]);
            a[(r, c)] = v;
            a[(c, r)] = v;
        }
    }
    let eig = a.symmetric_eigen();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| eig.eigenvalues[i].partial_cmp(&eig.eigenvalues[j]).unwrap());
    let lt = l.transpose();
    let mut vals = DVector::zeros(n);
    let mut vecs = DMatrix::zeros(n, n);
    for (col, &i) in order.iter().enumerate() {
        vals[col] = eig.eigenvalues[i];
        let y = eig.eigenvectors.column(i).into_owned();
        let phi = lt.solve_upper_triangular(&y).expect("triangular solve");
        vecs.set_column(col, &phi);
    }
    (vals, vecs)
}

/// Static solution K u = f with the listed DOFs fixed to zero.
pub fn static_solve(k: &DMatrix<f64>, f: &DVector<f64>, fixed: &[usize]) -> DVector<f64> {
    let n = k.nrows();
    let free: Vec<usize> = (0..n).filter(|i| !fixed.contains(i)).collect();
    let nf = free.len();
    let mut kr = DMatrix::zeros(nf, nf);
    let mut fr = DVector::zeros(nf);
    for (r, &i) in free.iter().enumerate() {
        fr[r] = f[i];
        for (c, &j) in free.iter().enumerate() {
            kr[(r, c)] = k[(i, j)];
        }
    }
    let ur = kr.cholesky().expect("constrained stiffness must be positive definite").solve(&fr);
    let mut u = DVector::zeros(n);
    for (r, &i) in free.iter().enumerate() {
        u[i] = ur[r];
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cantilever(n_el: usize, len: f64, dir: Vector3<f64>) -> (Vec<Vector3<f64>>, Vec<Element>) {
        let dir = dir.normalize();
        let nodes: Vec<_> = (0..=n_el).map(|i| dir * (len * i as f64 / n_el as f64)).collect();
        let sec = Section::square(0.0254, 0.0016);
        let els = (0..n_el)
            .map(|i| Element { a: i, b: i + 1, section: sec, material: Material::STEEL })
            .collect();
        (nodes, els)
    }

    #[test]
    fn cantilever_tip_deflection_matches_closed_form() {
        let len = 1.2;
        let p = 250.0;
        let sec = Section::square(0.0254, 0.0016);
        let ei = Material::STEEL.e * sec.iz;
        // Beam along a skew direction to exercise the transformation; load perpendicular.
        let dir = Vector3::new(1.0, 0.3, -0.5).normalize();
        let (nodes, els) = cantilever(8, len, dir);
        let (k, _) = assemble(&nodes, &els, &[]);
        let load_dir = dir.cross(&Vector3::y()).normalize();
        let mut f = DVector::zeros(k.nrows());
        let tip = nodes.len() - 1;
        for d in 0..3 {
            f[6 * tip + d] = p * load_dir[d];
        }
        let u = static_solve(&k, &f, &[0, 1, 2, 3, 4, 5]);
        let tip_u = Vector3::new(u[6 * tip], u[6 * tip + 1], u[6 * tip + 2]);
        let expected = p * len.powi(3) / (3.0 * ei);
        let got = tip_u.dot(&load_dir);
        assert!((got - expected).abs() / expected < 1e-9, "got {got}, expected {expected}");
        // Axial load: PL/EA.
        let mut f = DVector::zeros(k.nrows());
        for d in 0..3 {
            f[6 * tip + d] = 10_000.0 * dir[d];
        }
        let u = static_solve(&k, &f, &[0, 1, 2, 3, 4, 5]);
        let ax = Vector3::new(u[6 * tip], u[6 * tip + 1], u[6 * tip + 2]).dot(&dir);
        let expected = 10_000.0 * len / (Material::STEEL.e * sec.area);
        assert!((ax - expected).abs() / expected < 1e-9);
    }

    #[test]
    fn cantilever_first_bending_frequency_matches_closed_form() {
        let len = 1.0;
        let sec = Section::square(0.0254, 0.0016);
        let mat = Material::STEEL;
        let (nodes, els) = cantilever(20, len, Vector3::new(0.2, 0.0, 1.0));
        let (k, m) = assemble(&nodes, &els, &[]);
        // Remove root DOFs.
        let free: Vec<usize> = (6..k.nrows()).collect();
        let kr = k.select_rows(&free).select_columns(&free);
        let mr = m.select_rows(&free).select_columns(&free);
        let (vals, _) = generalized_eigen(&kr, &mr);
        let w1 = vals[0].sqrt();
        let beta = 1.875_104_068_7_f64;
        let expected = beta * beta * (mat.e * sec.iz / (mat.rho * sec.area * len.powi(4))).sqrt();
        assert!((w1 - expected).abs() / expected < 1e-3, "w1 {w1} expected {expected}");
        // Square section: the two first bending modes are degenerate.
        assert!((vals[1].sqrt() - expected).abs() / expected < 1e-3);
    }

    #[test]
    fn free_beam_has_six_rigid_modes_and_mass_normalised_vectors() {
        let (nodes, els) = cantilever(6, 1.0, Vector3::new(1.0, 1.0, 0.0));
        let (k, m) = assemble(&nodes, &els, &[(3, 5.0)]);
        let (vals, vecs) = generalized_eigen(&k, &m);
        let scale = vals[vals.len() - 1].abs();
        let near_zero = vals.iter().filter(|v| v.abs() < 1e-9 * scale).count();
        assert_eq!(near_zero, 6);
        let g = vecs.transpose() * &m * &vecs;
        for i in 0..g.nrows() {
            assert!((g[(i, i)] - 1.0).abs() < 1e-8);
        }
    }
}
