//! Tubular spaceframe: hand-authored geometry, FEM model, modal reduction and
//! derived rigid-body mass properties.
//!
//! The frame is authored for the right-hand side (+Z) and mirrored; centreline nodes are
//! shared. Riveted aluminium panels are represented as an X pair of equivalent pin-ish
//! braces (thin solid rods) whose shear stiffness equals that of the panel
//! (`A = G t d³ / (2 E a b)` per diagonal), with the panel mass lumped at its corners.

use crate::fem::{self, Element, Material, Section};
use nalgebra::{DMatrix, DVector, Matrix3, Matrix6, Point3, Vector3};

/// Kind of frame member (for rendering and reporting).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug)]
pub struct FrameParams {
    pub steel: Material,
    pub panel_material: Material,
    pub main_size: f64,
    pub main_wall: f64,
    pub secondary_size: f64,
    pub secondary_wall: f64,
    pub panel_thickness: f64,
}

impl Default for FrameParams {
    fn default() -> Self {
        FrameParams {
            steel: Material::STEEL,
            panel_material: Material::ALUMINIUM,
            main_size: 0.0254,
            main_wall: 0.0016,
            secondary_size: 0.019,
            secondary_wall: 0.0016,
            panel_thickness: 0.0010,
        }
    }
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
}

impl FrameDef {
    pub fn index(&self, name: &str) -> usize {
        self.try_index(name).unwrap_or_else(|| panic!("frame has no node named {name}"))
    }

    pub fn try_index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    fn add(&mut self, name: &str, p: [f64; 3]) {
        assert!(self.try_index(name).is_none(), "duplicate node {name}");
        self.names.push(name.to_string());
        self.nodes.push(Vector3::new(p[0], p[1], p[2]));
    }

    /// Add a node on the right (+z) and its mirror on the left; z == 0 adds one centre node.
    fn node(&mut self, name: &str, x: f64, y: f64, z: f64) {
        if z == 0.0 {
            self.add(name, [x, y, 0.0]);
        } else {
            self.add(&format!("{name}_r"), [x, y, z]);
            self.add(&format!("{name}_l"), [x, y, -z]);
        }
    }

    /// Resolve a symmetric name on one side ("r"/"l"); centre nodes have no suffix.
    fn side(&self, name: &str, s: &str) -> usize {
        self.try_index(&format!("{name}_{s}")).unwrap_or_else(|| self.index(name))
    }

    /// Member on both sides.
    fn tube(&mut self, a: &str, b: &str, kind: TubeKind) {
        for s in ["r", "l"] {
            let (ia, ib) = (self.side(a, s), self.side(b, s));
            self.tubes.push((ia, ib, kind));
        }
    }

    /// Cross member joining the right and left copies of a node.
    fn cross(&mut self, a: &str, b: &str, kind: TubeKind) {
        let (ia, ib) = (self.side(a, "r"), self.side(b, "l"));
        self.tubes.push((ia, ib, kind));
    }

    fn panel(&mut self, c: [&str; 4]) {
        for s in ["r", "l"] {
            let p = [self.side(c[0], s), self.side(c[1], s), self.side(c[2], s), self.side(c[3], s)];
            self.panels.push(p);
        }
    }

    /// Lumped mass split equally over the right and left copies.
    fn mass_sym(&mut self, name: &str, kg: f64, label: &str) {
        for s in ["r", "l"] {
            let i = self.side(name, s);
            self.masses.push((i, kg * 0.5, label.to_string()));
        }
    }

    fn mass_at(&mut self, name: &str, kg: f64, label: &str) {
        let i = self.index(name);
        self.masses.push((i, kg, label.to_string()));
    }

    /// The hand-authored roadster spaceframe with its lumped masses.
    pub fn roadster() -> FrameDef {
        use TubeKind::{Main as M, Secondary as S};
        let mut f = FrameDef::default();
        // ---- Nodes (right side; mirrored) -------------------------------------------
        // Nose frame.
        f.node("NB", 1.450, 0.140, 0.225); // nose bottom
        f.node("NT", 1.450, 0.400, 0.200); // nose top
        // Front suspension bay: wishbone pivots are frame nodes.
        f.node("LF", 1.250, 0.130, 0.225); // lower wishbone front pivot
        f.node("UF", 1.205, 0.370, 0.270); // upper wishbone front pivot
        f.node("RK", 1.230, 0.175, 0.140); // steering rack mount
        f.node("LR", 0.975, 0.130, 0.245); // lower wishbone rear pivot
        f.node("UR", 0.985, 0.370, 0.280); // upper wishbone rear pivot
        f.node("CT", 1.095, 0.500, 0.380); // front coil-over top mount
        // Engine bay.
        f.node("EB", 0.700, 0.120, 0.330); // bottom rail
        f.node("EM", 0.700, 0.290, 0.330); // engine mount
        f.node("ET", 0.700, 0.480, 0.330); // top rail
        // Footwell / scuttle station.
        f.node("SB", 0.300, 0.120, 0.480);
        f.node("SM", 0.300, 0.330, 0.490);
        f.node("ST", 0.300, 0.560, 0.490);
        f.node("SH", 0.300, 0.670, 0.250); // scuttle hoop
        f.node("TF", 0.300, 0.120, 0.120); // tunnel front bottom
        f.node("TT", 0.300, 0.420, 0.110); // tunnel front top (gearbox mount)
        f.node("SC", 0.300, 0.700, 0.000); // scuttle hoop centre
        // Cockpit.
        f.node("CB", -0.230, 0.120, 0.500);
        f.node("CU", -0.230, 0.560, 0.500);
        f.node("MB", -0.230, 0.120, 0.120); // tunnel mid bottom
        f.node("MT", -0.230, 0.400, 0.110); // tunnel mid top
        // Rear bulkhead.
        f.node("BB", -0.750, 0.120, 0.500);
        f.node("BM", -0.750, 0.320, 0.500); // radius arm front pivot
        f.node("BT", -0.750, 0.580, 0.500);
        f.node("AB", -0.750, 0.120, 0.150); // A-frame front pivot
        f.node("AT", -0.750, 0.420, 0.130);
        f.node("BC", -0.750, 0.580, 0.000); // rear bulkhead top centre
        // Roll hoop.
        f.node("HT", -0.800, 1.050, 0.400);
        // Rear suspension bay.
        f.node("QB", -1.120, 0.180, 0.430);
        f.node("QT", -1.120, 0.600, 0.460); // rear coil-over top mount
        f.node("D1", -0.950, 0.180, 0.150); // diff mount front
        f.node("D2", -1.250, 0.360, 0.150); // diff mount rear
        f.node("ZB", -1.250, 0.200, 0.430); // rear end bottom
        f.node("ZT", -1.250, 0.560, 0.430); // rear end top

        // ---- Members ---------------------------------------------------------------
        // Nose.
        f.tube("NB", "NT", S);
        f.tube("NB", "LF", M);
        f.tube("NT", "UF", M);
        f.tube("NB", "UF", S);
        f.cross("NB", "NB", M);
        f.cross("NT", "NT", S);
        // Front suspension bay.
        f.tube("LF", "UF", S);
        f.tube("LF", "LR", M);
        f.tube("UF", "UR", M);
        f.tube("LR", "UR", S);
        f.tube("LF", "UR", S);
        f.tube("UF", "CT", S);
        f.tube("UR", "CT", S);
        f.tube("RK", "LF", S);
        f.tube("RK", "NB", S);
        f.cross("RK", "RK", S);
        f.cross("UF", "UF", S);
        f.cross("LR", "LR", M);
        f.cross("CT", "CT", S);
        // Engine bay.
        f.tube("LR", "EB", M);
        f.tube("UR", "ET", M);
        f.tube("EB", "EM", S);
        f.tube("EM", "ET", S);
        f.tube("LR", "EM", S);
        f.tube("UR", "EM", S);
        f.tube("CT", "ET", S);
        // Footwell to scuttle.
        f.tube("EB", "SB", M);
        f.tube("ET", "ST", M);
        f.tube("EM", "SM", S);
        f.tube("SB", "SM", S);
        f.tube("SM", "ST", S);
        f.tube("EB", "SM", S);
        f.tube("EM", "ST", S);
        f.tube("EB", "TF", S);
        f.tube("ET", "TT", S);
        // Scuttle station.
        f.tube("SB", "TF", M);
        f.tube("TF", "TT", S);
        f.tube("ST", "SH", S);
        f.tube("SH", "SC", S);
        f.tube("SH", "TT", S);
        f.cross("TF", "TF", M);
        f.cross("TT", "TT", S);
        // Cockpit sides.
        f.tube("SB", "CB", M);
        f.tube("CB", "BB", M);
        f.tube("ST", "CU", M);
        f.tube("CU", "BT", M);
        f.tube("CB", "CU", S);
        // Transmission tunnel.
        f.tube("TF", "MB", M);
        f.tube("MB", "AB", M);
        f.tube("TT", "MT", S);
        f.tube("MT", "AT", S);
        f.tube("MB", "MT", S);
        f.tube("TF", "MT", S);
        f.tube("MB", "AT", S);
        f.tube("CB", "MB", S);
        // Rear bulkhead.
        f.tube("BB", "BM", M);
        f.tube("BM", "BT", M);
        f.tube("BB", "AB", M);
        f.tube("AB", "AT", S);
        f.tube("BT", "BC", M);
        f.tube("BM", "AT", S);
        f.tube("AT", "BC", S);
        f.cross("AB", "AB", M);
        // Roll hoop.
        f.tube("BT", "HT", M);
        f.cross("HT", "HT", M);
        f.tube("HT", "QT", S);
        // Rear suspension bay.
        f.tube("BB", "QB", M);
        f.tube("BT", "QT", M);
        f.tube("BM", "QB", S);
        f.tube("BM", "QT", S);
        f.tube("QB", "QT", S);
        f.tube("QB", "ZB", M);
        f.tube("QT", "ZT", M);
        f.tube("ZB", "ZT", S);
        f.tube("QB", "ZT", S);
        f.tube("AB", "D1", S);
        f.tube("D1", "QB", S);
        f.tube("D2", "ZB", S);
        f.tube("D2", "ZT", S);
        f.tube("D1", "D2", S);
        f.tube("AT", "D2", S);
        f.tube("AB", "QB", S);
        f.cross("D1", "D1", S);
        f.cross("D2", "D2", S);
        f.cross("ZB", "ZB", M);
        f.cross("ZT", "ZT", M);
        f.cross("QT", "QT", S);

        // ---- Riveted aluminium panels -------------------------------------------------
        f.panel(["SB", "CB", "CU", "ST"]); // cockpit side, front
        f.panel(["CB", "BB", "BT", "CU"]); // cockpit side, rear
        f.panel(["SB", "TF", "MB", "CB"]); // floor, front
        f.panel(["CB", "MB", "AB", "BB"]); // floor, rear
        f.panel(["TF", "MB", "MT", "TT"]); // tunnel side, front
        f.panel(["MB", "AB", "AT", "MT"]); // tunnel side, rear
        f.panel(["BM", "AT", "BC", "BT"]); // rear bulkhead, upper
        f.panel(["EB", "SB", "SM", "EM"]); // footwell outer side
        f.panel(["BB", "QB", "QT", "BT"]); // rear side, front
        f.panel(["QB", "ZB", "ZT", "QT"]); // rear side, rear

        // ---- Lumped masses (kg) ------------------------------------------------------
        // Engine + gearbox (130 kg) on engine mounts, gearbox/tunnel mount and front of sump.
        f.mass_sym("EM", 56.0, "engine");
        f.mass_sym("ET", 30.0, "engine (head, cams, inlet)");
        f.mass_sym("TT", 36.0, "gearbox");
        f.mass_sym("LR", 8.0, "engine front");
        // Driver (75 kg), right-hand drive: seat between the right side and the tunnel.
        for (n, kg) in [("CB_r", 6.0), ("MB_r", 6.0), ("BB_r", 6.0), ("AB_r", 6.0), ("BM_r", 12.0),
            ("AT_r", 12.0), ("BT_r", 10.0), ("CU_r", 9.0), ("MT_r", 4.0), ("HT_r", 4.0)]
        {
            f.mass_at(n, kg, "driver");
        }
        f.mass_sym("D1", 12.0, "differential");
        f.mass_sym("D2", 13.0, "differential");
        f.mass_sym("QB", 8.0, "fuel");
        f.mass_sym("ZB", 8.0, "fuel");
        f.mass_sym("QT", 5.0, "fuel");
        f.mass_sym("ZT", 5.0, "fuel");
        f.mass_sym("ZT", 10.0, "battery");
        f.mass_sym("NB", 6.0, "radiator");
        f.mass_sym("NT", 6.0, "radiator");
        // Body, trim and ancillaries.
        f.mass_sym("NT", 8.0, "nose cone, lights");
        f.mass_sym("CT", 8.0, "front wings, bonnet");
        f.mass_sym("ET", 12.0, "bonnet, intake, ancillaries");
        f.mass_sym("EB", 8.0, "exhaust manifold, alternator");
        f.mass_sym("SH", 14.0, "dash, instruments, screen");
        f.mass_sym("ST", 14.0, "screen frame, wiring");
        f.mass_sym("SM", 8.0, "pedal box, master cylinders");
        f.mass_sym("TF", 6.0, "propshaft, gear linkage");
        f.mass_sym("CB", 8.0, "seats, exhaust");
        f.mass_sym("BB", 12.0, "seats, harness");
        f.mass_sym("CU", 10.0, "side screens, trim");
        f.mass_sym("BT", 12.0, "hood, trim");
        f.mass_sym("HT", 8.0, "roll-bar padding, belts");
        f.mass_sym("QT", 18.0, "rear wings, lights");
        f.mass_sym("ZT", 22.0, "rear body, spare");
        f.mass_sym("D2", 8.0, "half-shafts (inboard)");
        f.mass_sym("SM", 6.0, "exhaust silencer");
        f.mass_sym("UF", 4.0, "coolant header, horns, brake lines");
        f.mass_sym("NT", 2.0, "number plate, grille");
        f.mass_sym("ET", 6.0, "air box, wiring loom");
        f.mass_sym("LR", 2.0, "oil and coolant pipework");
        f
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
        let mut lumped: Vec<(usize, f64)> = def.masses.iter().map(|&(n, kg, _)| (n, kg)).collect();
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

/// Static torsional stiffness between axle planes: rear coil-over top and rear bay bottom
/// nodes held (translations), equal and opposite vertical loads at the front coil-over tops.
pub fn torsional_stiffness(def: &FrameDef, k: &DMatrix<f64>) -> f64 {
    let mut fixed = Vec::new();
    for name in ["QT_r", "QT_l", "QB_r", "QB_l"] {
        let i = def.index(name);
        fixed.extend([6 * i, 6 * i + 1, 6 * i + 2]);
    }
    let (fr, fl) = (def.index("CT_r"), def.index("CT_l"));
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

    #[test]
    fn frame_has_six_rigid_modes_and_credible_mass_and_stiffness() {
        let fm = FrameModel::new(FrameDef::roadster(), &FrameParams::default(), 6, 150.0);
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
        let def = FrameDef::roadster();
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
