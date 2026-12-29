//! Tubular spaceframe: hand-authored geometry, FEM model, modal reduction and
//! derived rigid-body mass properties.
//!
//! The frame is authored for the right-hand side (+Z) and mirrored; centreline nodes are
//! shared. Riveted aluminium panels are represented as an X pair of equivalent pin-ish
//! braces (thin solid rods) whose shear stiffness equals that of the panel
//! (`A = G t d³ / (2 E a b)` per diagonal), with the panel mass lumped at its corners.

use serde::{Deserialize, Serialize};
use crate::fem::{self, Element, Material, Section};
use nalgebra::{DMatrix, DVector, Matrix3, Matrix6, Point3, Vector3};

/// Kind of frame member (for rendering and reporting).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TubeKind {
    /// 25.4 mm square main rail.
    Main,
    /// 19 mm round secondary tube / diagonal.
    Secondary,
    /// Equivalent brace standing in for a riveted aluminium panel.
    Panel,
}

/// One frame member, for rendering: node indices plus section size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    pub a: usize,
    pub b: usize,
    pub kind: TubeKind,
    /// Outside size [m]: square width, round diameter, or equivalent rod diameter for panels.
    pub size: f64,
    /// Wall thickness [m] (panel sheet thickness for panels).
    pub wall: f64,
    /// True for round sections.
    pub round: bool,
}

/// Frame material and section choices.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameParams {
    pub steel: Material,
    pub panel_material: Material,
    pub main_size: f64,
    pub main_wall: f64,
    pub secondary_size: f64,
    pub secondary_wall: f64,
    pub panel_thickness: f64,
}

/// A frame as authored: named nodes, members, panels and lumped masses.
#[derive(Clone, Debug, Default)]
pub struct FrameDef {
    pub names: Vec<String>,
    pub nodes: Vec<Vector3<f64>>,
    /// (a, b, kind) with kind Main or Secondary.
    pub tubes: Vec<(usize, usize, TubeKind)>,
    /// Quad panels (corner node indices, in order round the edge).
    pub panels: Vec<[usize; 4]>,
    /// Lumped masses (node, kg, label).
    pub masses: Vec<(usize, f64, String)>,
    /// Masses put aboard after the springs are set (node, kg, label): a passenger. Part of
    /// the car's mass, centre and inertia, but not of the load `Car::new` sets the springs
    /// for, so the car sags and leans under them.
    pub aboard: Vec<(usize, f64, String)>,
    /// Nodes of the torsional stiffness check (base names of symmetric pairs): the front
    /// pair loaded, the two rear pairs held. None: the roadster's (CT; QT, QB).
    pub torsion_nodes: Option<(String, [String; 2])>,
}

impl FrameDef {
    pub fn index(&self, name: &str) -> usize {
        self.try_index(name).unwrap_or_else(|| panic!("frame has no node named {name}"))
    }

    pub fn try_index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub(crate) fn add(&mut self, name: &str, p: [f64; 3]) {
        assert!(self.try_index(name).is_none(), "duplicate node {name}");
        self.names.push(name.to_string());
        self.nodes.push(Vector3::new(p[0], p[1], p[2]));
    }

    /// Add a node on the right (+z) and its mirror on the left; z == 0 adds one centre node.
    pub(crate) fn node(&mut self, name: &str, x: f64, y: f64, z: f64) {
        if z == 0.0 {
            self.add(name, [x, y, 0.0]);
        } else {
            self.add(&format!("{name}_r"), [x, y, z]);
            self.add(&format!("{name}_l"), [x, y, -z]);
        }
    }

    /// Resolve a symmetric name on one side ("r"/"l"); centre nodes have no suffix.
    pub(crate) fn side(&self, name: &str, s: &str) -> usize {
        self.try_index(&format!("{name}_{s}")).unwrap_or_else(|| self.index(name))
    }

    /// Member on both sides.
    pub(crate) fn tube(&mut self, a: &str, b: &str, kind: TubeKind) {
        for s in ["r", "l"] {
            let (ia, ib) = (self.side(a, s), self.side(b, s));
            self.tubes.push((ia, ib, kind));
        }
    }

    /// Cross member joining the right and left copies of a node.
    pub(crate) fn cross(&mut self, a: &str, b: &str, kind: TubeKind) {
        let (ia, ib) = (self.side(a, "r"), self.side(b, "l"));
        self.tubes.push((ia, ib, kind));
    }

    pub(crate) fn panel(&mut self, c: [&str; 4]) {
        for s in ["r", "l"] {
            let p = [self.side(c[0], s), self.side(c[1], s), self.side(c[2], s), self.side(c[3], s)];
            self.panels.push(p);
        }
    }

    /// Lumped mass split equally over the right and left copies.
    pub(crate) fn mass_sym(&mut self, name: &str, kg: f64, label: &str) {
        for s in ["r", "l"] {
            let i = self.side(name, s);
            self.masses.push((i, kg * 0.5, label.to_string()));
        }
    }

    pub(crate) fn mass_at(&mut self, name: &str, kg: f64, label: &str) {
        let i = self.index(name);
        self.masses.push((i, kg, label.to_string()));
    }

    /// Lumped mass put aboard after the springs are set (see `aboard`).
    pub(crate) fn put_aboard(&mut self, name: &str, kg: f64, label: &str) {
        let i = self.index(name);
        self.aboard.push((i, kg, label.to_string()));
    }
}

/// Assembled and reduced frame model.
#[derive(Clone, Debug)]
pub struct FrameModel {
    pub def: FrameDef,
    pub tubes: Vec<Tube>,
    pub elements: Vec<Element>,
    /// Undeformed node positions (chassis frame).
    pub nodes: Vec<Point3<f64>>,
    /// Steel tube mass [kg].
    pub tube_mass: f64,
    /// Aluminium panel mass [kg].
    pub panel_mass: f64,
    /// Total sprung mass (frame + panels + lumped) [kg].
    pub mass: f64,
    /// Centre of mass (chassis frame).
    pub cg: Vector3<f64>,
    /// Inertia tensor about the CG (chassis axes).
    pub inertia: Matrix3<f64>,
    /// Natural frequencies of all elastic modes found, ascending [Hz] (first 20).
    pub elastic_freqs_hz: Vec<f64>,
    /// Number of near-zero (rigid-body) eigenvalues.
    pub rigid_modes: usize,
    /// Retained elastic modes: angular frequencies [rad/s].
    pub omega: Vec<f64>,
    /// Retained mode shapes, translation part per node: phi[mode][node].
    pub phi_t: Vec<Vec<Vector3<f64>>>,
    /// Retained mode shapes, rotation part per node.
    pub phi_r: Vec<Vec<Vector3<f64>>>,
    /// Axial strain per tube per unit modal coordinate: strain[mode][tube].
    pub strain: Vec<Vec<f64>>,
    /// Modal gravity participation φᵀ M (unit translation in x, y, z) per mode.
    pub gravity_participation: Vec<Vector3<f64>>,
    /// Static torsional stiffness between axle planes [Nm/deg].
    pub torsional_stiffness: f64,
}

impl FrameModel {
    /// Build the FEM, solve the free-free eigenproblem and keep up to `n_flex` elastic modes
    /// below `cap_hz`.
    pub fn new(def: FrameDef, p: &FrameParams, n_flex: usize, cap_hz: f64) -> FrameModel {
        let main = Section::square(p.main_size, p.main_wall);
        let sec = Section::round(p.secondary_size, p.secondary_wall);
        let mut elements = Vec::new();
        let mut tubes = Vec::new();
        let mut tube_mass = 0.0;
        for &(a, b, kind) in &def.tubes {
            let (section, size, wall, round) = match kind {
                TubeKind::Main => (main, p.main_size, p.main_wall, false),
                _ => (sec, p.secondary_size, p.secondary_wall, true),
            };
            let len = (def.nodes[b] - def.nodes[a]).norm();
            tube_mass += p.steel.rho * section.area * len;
            elements.push(Element { a, b, section, material: p.steel });
            tubes.push(Tube { a, b, kind, size, wall, round });
        }
        // Panels: X pair of equivalent braces, massless; panel mass lumped at corners.
        let mut lumped: Vec<(usize, f64)> = def.masses.iter().chain(&def.aboard).map(|&(n, kg, _)| (n, kg)).collect();
        let mut panel_mass = 0.0;
        let pm = p.panel_material;
        let massless = Material { rho: 0.0, ..pm };
        for c in &def.panels {
            let x = |i: usize| def.nodes[c[i]];
            let a = 0.5 * ((x(1) - x(0)).norm() + (x(2) - x(3)).norm());
            let b = 0.5 * ((x(3) - x(0)).norm() + (x(2) - x(1)).norm());
            let area_quad = 0.5 * ((x(2) - x(0)).cross(&(x(3) - x(1)))).norm();
            let m = pm.rho * area_quad * p.panel_thickness;
            panel_mass += m;
            for &n in c {
                lumped.push((n, m / 4.0));
            }
            for (i, j) in [(0usize, 2usize), (1, 3)] {
                let d = (x(j) - x(i)).norm();
                let area = pm.g * p.panel_thickness * d.powi(3) / (2.0 * pm.e * a * b);
                let section = Section::rod_with_area(area);
                elements.push(Element { a: c[i], b: c[j], section, material: massless });
                tubes.push(Tube {
                    a: c[i],
                    b: c[j],
                    kind: TubeKind::Panel,
                    size: (4.0 * area / std::f64::consts::PI).sqrt(),
                    wall: p.panel_thickness,
                    round: true,
                });
            }
        }
        let (k, m) = fem::assemble(&def.nodes, &elements, &lumped);
        let n_nodes = def.nodes.len();

        // Rigid-body mass properties from M.
        let mut phir = DMatrix::zeros(6 * n_nodes, 6);
        for (i, r) in def.nodes.iter().enumerate() {
            for d in 0..3 {
                phir[(6 * i + d, d)] = 1.0;
                phir[(6 * i + 3 + d, 3 + d)] = 1.0;
            }
            // u = θ × r = -[r]× θ
            let rx = r.cross_matrix();
            for a in 0..3 {
                for b in 0..3 {
                    phir[(6 * i + a, 3 + b)] = -rx[(a, b)];
                }
            }
        }
        let mrr = phir.transpose() * &m * &phir;
        let mass = mrr[(0, 0)];
        let mtt = mrr.fixed_view::<3, 3>(0, 3).into_owned();
        let cx = -mtt / mass;
        let cg = Vector3::new(cx[(2, 1)], cx[(0, 2)], cx[(1, 0)]);
        let io = mrr.fixed_view::<3, 3>(3, 3).into_owned();
        let inertia = io - mass * (cg.norm_squared() * Matrix3::identity() - cg * cg.transpose());

        // Free-free eigenproblem.
        let (vals, vecs) = fem::generalized_eigen(&k, &m);
        let freqs: Vec<f64> = vals.iter().map(|v| v.max(0.0).sqrt() / (2.0 * std::f64::consts::PI)).collect();
        let rigid_modes = freqs.iter().filter(|&&f| f < 0.5).count();
        let elastic: Vec<usize> = (0..freqs.len()).filter(|&i| freqs[i] >= 0.5).collect();
        let elastic_freqs_hz: Vec<f64> = elastic.iter().take(20).map(|&i| freqs[i]).collect();
        let kept: Vec<usize> = elastic.iter().copied().filter(|&i| freqs[i] <= cap_hz).take(n_flex).collect();

        let mut omega = Vec::new();
        let mut phi_t = Vec::new();
        let mut phi_r = Vec::new();
        let mut strain = Vec::new();
        let mut gravity_participation = Vec::new();
        for &i in &kept {
            omega.push(vals[i].sqrt());
            let col = vecs.column(i);
            let t: Vec<Vector3<f64>> =
                (0..n_nodes).map(|n| Vector3::new(col[6 * n], col[6 * n + 1], col[6 * n + 2])).collect();
            let r: Vec<Vector3<f64>> =
                (0..n_nodes).map(|n| Vector3::new(col[6 * n + 3], col[6 * n + 4], col[6 * n + 5])).collect();
            let s: Vec<f64> = tubes
                .iter()
                .map(|tb| {
                    let e = def.nodes[tb.b] - def.nodes[tb.a];
                    let l = e.norm();
                    (t[tb.b] - t[tb.a]).dot(&(e / l)) / l
                })
                .collect();
            let mphi = &m * col;
            let mut g = Vector3::zeros();
            for n in 0..n_nodes {
                for d in 0..3 {
                    g[d] += mphi[6 * n + d];
                }
            }
            gravity_participation.push(g);
            phi_t.push(t);
            phi_r.push(r);
            strain.push(s);
        }

        let torsional_stiffness = torsional_stiffness(&def, &k);
        let nodes = def.nodes.iter().map(|v| Point3::from(*v)).collect();
        FrameModel {
            def,
            tubes,
            elements,
            nodes,
            tube_mass,
            panel_mass,
            mass,
            cg,
            inertia,
            elastic_freqs_hz,
            rigid_modes,
            omega,
            phi_t,
            phi_r,
            strain,
            gravity_participation,
            torsional_stiffness,
        }
    }

    /// The frame's nodes alone, nothing of it solved: what the axles are fixed to where only their
    /// masses are asked for (`standing`).
    pub(crate) fn bare(def: FrameDef) -> FrameModel {
        FrameModel {
            nodes: def.nodes.iter().map(|v| Point3::from(*v)).collect(),
            def,
            tubes: Vec::new(),
            elements: Vec::new(),
            tube_mass: 0.0,
            panel_mass: 0.0,
            mass: 0.0,
            cg: Vector3::zeros(),
            inertia: Matrix3::zeros(),
            elastic_freqs_hz: Vec::new(),
            rigid_modes: 0,
            omega: Vec::new(),
            phi_t: Vec::new(),
            phi_r: Vec::new(),
            strain: Vec::new(),
            gravity_participation: Vec::new(),
            torsional_stiffness: 0.0,
        }
    }

    pub fn n_flex(&self) -> usize {
        self.omega.len()
    }

    /// Rigid-body mass matrix about the CG (chassis axes).
    pub fn rigid_mass_matrix(&self) -> Matrix6<f64> {
        let mut m = Matrix6::zeros();
        m.fixed_view_mut::<3, 3>(0, 0).copy_from(&(Matrix3::identity() * self.mass));
        m.fixed_view_mut::<3, 3>(3, 3).copy_from(&self.inertia);
        m
    }
}

/// Static torsional stiffness between axle planes: two rear node pairs held (translations;
/// the roadster's rear coil-over tops and rear bay bottoms), equal and opposite vertical
/// loads at a front pair (the roadster's front coil-over tops). See `FrameDef::torsion_nodes`.
pub fn torsional_stiffness(def: &FrameDef, k: &DMatrix<f64>) -> f64 {
    let (front, rear) = match &def.torsion_nodes {
        Some((f, r)) => (f.clone(), r.clone()),
        None => ("CT".to_string(), ["QT".to_string(), "QB".to_string()]),
    };
    let mut fixed = Vec::new();
    for base in &rear {
        for s in ["r", "l"] {
            let i = def.index(&format!("{base}_{s}"));
            fixed.extend([6 * i, 6 * i + 1, 6 * i + 2]);
        }
    }
    let (fr, fl) = (def.index(&format!("{front}_r")), def.index(&format!("{front}_l")));
    let load = 1000.0;
    let mut f = DVector::zeros(k.nrows());
    f[6 * fr + 1] = load;
    f[6 * fl + 1] = -load;
    let u = fem::static_solve(k, &f, &fixed);
    let width = def.nodes[fr].z - def.nodes[fl].z;
    let torque = load * width;
    let theta = (u[6 * fr + 1] - u[6 * fl + 1]) / width;
    torque / theta.to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The roadster, from her file.
    fn roadster() -> crate::CarParams {
        crate::CarFile::of_the_repository("scheggia").params()
    }

    #[test]
    fn frame_has_six_rigid_modes_and_credible_mass_and_stiffness() {
        let fm = FrameModel::new(roadster().body.frame, &roadster().frame_params, 6, 150.0);
        assert_eq!(fm.rigid_modes, 6, "free-free frame must have exactly 6 rigid-body modes");
        assert!(fm.elastic_freqs_hz[0] > 5.0, "no near-mechanisms: first elastic {} Hz", fm.elastic_freqs_hz[0]);
        let bare = fm.tube_mass;
        assert!((45.0..=85.0).contains(&bare), "bare frame mass {bare} kg");
        let kt = fm.torsional_stiffness;
        assert!((1500.0..=6000.0).contains(&kt), "torsional stiffness {kt} Nm/deg");
        let n = fm.nodes.len();
        assert!((50..=70).contains(&n), "node count {n}");
        let steel = fm.tubes.iter().filter(|t| t.kind != TubeKind::Panel).count();
        assert!((130..=180).contains(&steel), "tube count {steel}");
    }

    #[test]
    fn frame_is_symmetric() {
        let def = roadster().body.frame;
        for (i, name) in def.names.iter().enumerate() {
            if let Some(base) = name.strip_suffix("_r") {
                let j = def.index(&format!("{base}_l"));
                let (a, b) = (def.nodes[i], def.nodes[j]);
                assert_eq!(a.x, b.x);
                assert_eq!(a.y, b.y);
                assert_eq!(a.z, -b.z);
            }
        }
    }
}
